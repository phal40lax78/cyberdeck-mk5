// The visor on Character view's windows (visor.rs). Each window's picture is
// laid out flat, as ever; this bends it for the corner the window will stand
// at, so the picture, its items and its regions are the bent ones, and the
// window grows past its box (only up and down: the bend leaves x alone) to
// hold what the bend carried out of it. The windows that stand fast at a
// screen's corner or edge (the gauges, the quests) are held inside the work
// area, bent again once at the place they are moved to.
//
// The warp depends on where on the screen a point is, so a window that
// moves is bent anew: the bar and the box in every layout, the stage once
// its corner is not the one it was bent for (App::put_stage). The hover card
// is not bent: it is laid out flat, beside the bent row.

use crate::win32::RECT;
use slint::ComponentHandle;

use super::App;
use crate::panel::Item;
use crate::scene::Prim;
use crate::visor::{self, Visor};

/// A window's picture bent, and where the window goes for it. `origin` and
/// `size` are the window's, screen pixels; `grow`, how far it grew past its
/// designed box above and below, device pixels.
pub(super) struct Bent {
    pub(super) prims: Vec<Prim>,
    /// where each of the flat picture's prims has its first piece in `prims`
    /// (visor::Warped.at)
    pub(super) at: Vec<usize>,
    pub(super) origin: (i32, i32),
    pub(super) size: (i32, i32),
    pub(super) grow: (i32, i32),
    visor: Option<Visor>,
    /// units every y was moved down by, for the growth above
    lift: f64,
}

impl Bent {
    /// `prims` left as they are: the window as designed.
    pub(super) fn flat(prims: Vec<Prim>, size: (i32, i32), origin: (i32, i32)) -> Bent {
        Bent {
            at: (0..prims.len()).collect(),
            prims,
            origin,
            size,
            grow: (0, 0),
            visor: None,
            lift: 0.0,
        }
    }

    /// A rect of the flat picture (units) where it lies in the window now:
    /// bent, and moved with the picture.
    pub(super) fn rect(&self, r: [f64; 4]) -> [f64; 4] {
        self.moved(self.bent(r))
    }

    /// A rect as the visor bends it, but not moved with the window's growth:
    /// in units from the corner the window was bent for.
    pub(super) fn bent(&self, r: [f64; 4]) -> [f64; 4] {
        self.visor.as_ref().map_or(r, |v| visor::warp_rect(v, r))
    }

    /// A rect moved with the picture only, for art that does not bend.
    pub(super) fn moved(&self, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
        [x, y + self.lift, w, h]
    }

    /// A row's rect as it stands at the row's middle column: the bent row
    /// slants across its width, and its bounding box (`bent`) reaches into the
    /// rows above and below it; this one meets them edge to edge, that a
    /// point is in one row only. Not moved with the window's growth.
    pub(super) fn mid(&self, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
        let Some(v) = &self.visor else {
            return [x, y, w, h];
        };
        let c = x + w / 2.0;
        let (top, bottom) = (v.map(c, y).1, v.map(c, y + h).1);
        [x, top, w, bottom - top]
    }

    /// An item with its rect and its tile where the window now has them.
    pub(super) fn item(&self, mut it: Item) -> Item {
        it.rect = self.moved(self.mid(it.rect));
        it.tile = it.tile.map(|t| self.moved(self.mid(t)));
        it
    }
}

/// The stage's art, which the game does not bend: the character's pictures
/// and the hit that moves it (hud::draw_stage).
pub(super) fn art(_: usize, p: &Prim) -> bool {
    p.kind == 4 || (p.kind == 3 && p.id.as_str() == "character")
}

/// How far a window's prims reach above and below its box, whole device
/// pixels: the picture's top and bottom against the window's `0` and
/// `height`. A cut prim reaches only as far as its cut.
fn reach(prims: &[Prim], height: i32, px: f64) -> (i32, i32) {
    let (mut top, mut bottom) = (0.0_f64, f64::from(height));
    for p in prims {
        let (mut y0, mut y1) = (p.y, p.y + p.h);
        if p.boxed {
            (y0, y1) = (y0.max(p.by), y1.min(p.by + p.bh));
        }
        top = top.min(f64::from(y0) * px);
        bottom = bottom.max(f64::from(y1) * px);
    }
    // a hair of slack, that float noise does not grow a window a pixel
    let up = (-top - 1e-3).ceil().max(0.0) as i32;
    let down = (bottom - 1e-3).ceil() as i32 - height;
    (up, down.max(0))
}

impl App {
    /// The monitor's visor for a window at `origin` (screen px) at `px`
    /// device pixels a unit: none out of Character view, nor before the
    /// monitor is known.
    fn visor_at(&self, origin: (i32, i32), px: f64) -> Option<Visor> {
        let m: RECT = self.monitor;
        (self.hud_shown && m.right > m.left && m.bottom > m.top).then(|| {
            Visor::new(
                [
                    f64::from(m.left),
                    f64::from(m.top),
                    f64::from(m.right),
                    f64::from(m.bottom),
                ],
                (f64::from(origin.0), f64::from(origin.1)),
                px,
            )
        })
    }

    /// Window `win`'s `prims` (a window `size` px, its corner meant to be at
    /// `origin`) bent by the visor, and the window grown to hold them. With
    /// `limits`, the top and bottom screen rows the window is to stay
    /// between: one that grows out of them is moved back in, the picture
    /// bent again for the place it is moved to (twice is enough: the bend
    /// changes little with a few dozen pixels). `keep` says which prims are
    /// art, left as they are.
    pub(super) fn bend(
        &self,
        win: usize,
        prims: Vec<Prim>,
        size: (i32, i32),
        origin: (i32, i32),
        limits: Option<(i32, i32)>,
        keep: &dyn Fn(usize, &Prim) -> bool,
    ) -> Bent {
        let px = f64::from(self.scenes[win].window().scale_factor());
        let Some(mut v) = self.visor_at(origin, px) else {
            return Bent::flat(prims, size, origin);
        };
        let mut origin = origin;
        let mut w = visor::warp_kept(
            &prims,
            &v,
            &self.m,
            keep,
            self.warps.borrow_mut().entry(win).or_default(),
        );
        let mut grow = reach(&w.prims, size.1, px);
        if let Some((lo, hi)) = limits {
            let top = origin.1 - grow.0;
            let bottom = origin.1 + size.1 + grow.1;
            let mut d = if bottom > hi { hi - bottom } else { 0 };
            if top + d < lo {
                d = lo - top;
            }
            if d != 0 {
                origin.1 += d;
                v = self.visor_at(origin, px).unwrap_or(v);
                w = visor::warp_kept(
                    &prims,
                    &v,
                    &self.m,
                    keep,
                    self.warps.borrow_mut().entry(win).or_default(),
                );
                grow = reach(&w.prims, size.1, px);
            }
        }
        let lift = f64::from(grow.0) / px;
        if grow.0 != 0 {
            for q in &mut w.prims {
                q.y += lift as f32;
                if q.boxed {
                    q.by += lift as f32;
                }
            }
        }
        Bent {
            prims: w.prims,
            at: w.at,
            origin: (origin.0, origin.1 - grow.0),
            size: (size.0, size.1 + grow.0 + grow.1),
            grow,
            visor: Some(v),
            lift,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use slint::Model;

    use super::super::stage::Content;
    use super::super::{GAUGE, PANEL, QUESTS, SAY, rect_of, test_app};
    use super::*;
    use crate::card::daemons::{HOP_LIFT, lift};
    use crate::hud;
    use crate::model::Rect;
    use crate::scene;

    const NOW: i64 = 1_760_000_000_000;

    fn chat(key: &str, status: &str, cwd: &str, project: &str, title: &str) -> Value {
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
            "cwd": cwd, "project": project, "title": title, "since": NOW - 61_000 })
    }

    /// Four chats in two folders, and Claude's usage for the gauge.
    fn snap() -> Value {
        json!({ "schema": 1, "at": NOW,
            "header": { "usage": [{ "provider": "claude", "status": "2m ago", "windows": [
                { "label": "5h", "percent": 30, "severity": "normal", "resetsAt": NOW + 7_200_000 },
                { "label": "week", "percent": 81, "severity": "warning", "resetsAt": NOW + 200_000_000 }] }] },
            "rows": [
                chat("a", "idle", "C:/w/atlas", "Atlas", "Draw the map of the harbour"),
                chat("b", "busy", "C:/w/forge", "Forge", "Cast the blade"),
                chat("c", "waiting", "C:/w/forge", "Forge", "Answer the smith"),
                chat("d", "idle", "C:/w/ledger", "Ledger", "Balance the books"),
            ] })
    }

    /// Character view on a 1920 x 1080 monitor, its work area 1040 high, the
    /// stage's corner at `stage`, the panel placed - all drawn once.
    fn hud_app(name: &str, stage: (i32, i32)) -> App {
        let mut a = test_app(name);
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        a.monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.pos[PANEL] = stage;
        a.snap = snap().into();
        a.redraw_hud(NOW);
        a
    }

    /// One gauge at rest, the one nearest its limit; the pointer on it opens
    /// the others under it, and off it they go. The one at rest does not
    /// move, nor does the stage.
    #[test]
    fn the_pointer_on_the_gauge_opens_the_others() {
        let mut a = hud_app("gauges-open", (700, 400));
        let mut s = snap();
        s["header"]["usage"].as_array_mut().unwrap().insert(
            0,
            json!({ "provider": "codex", "status": "1m ago", "spentAt": NOW, "windows": [
                { "label": "5h", "percent": 12, "severity": "normal", "resetsAt": NOW + 7_200_000 }] }),
        );
        a.snap = s.into();
        a.redraw_hud(NOW);
        a.visible[GAUGE] = true;
        // a test's app has no window for App::redraw to draw in
        let look = |a: &mut App, at| {
            a.gauges_check(Some(at));
            a.redraw_hud(NOW);
        };
        let usage = |a: &App| -> Vec<(String, Rect)> {
            a.gauge_items
                .iter()
                .filter(|i| i.key.starts_with("usage:"))
                .map(|i| (i.key.clone(), a.gauge_rect(i.rect)))
                .collect()
        };
        let rest = usage(&a);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].0, "usage:claude");
        let stage = a.pos[PANEL];
        let r = rest[0].1;
        look(&mut a, (r.x + r.w / 2, r.y + r.h / 2));
        let open = usage(&a);
        assert_eq!(open.len(), 2);
        assert_eq!(open[0], rest[0], "the one at rest holds still");
        assert_eq!(open[1].0, "usage:codex");
        assert!(open[1].1.y >= r.y + r.h, "under it");
        assert_eq!(a.pos[PANEL], stage);
        // onto the lower one: kept
        let r = open[1].1;
        look(&mut a, (r.x + r.w / 2, r.y + r.h / 2));
        assert_eq!(usage(&a).len(), 2);
        look(&mut a, (-5000, -5000));
        assert_eq!(usage(&a), rest);
    }

    fn prims_of(a: &App, win: usize) -> Vec<Prim> {
        a.scenes[win].get_prims().iter().collect()
    }

    /// The runs `text` was split into, in the bent picture; none if it is
    /// not there in whole.
    fn runs<'a>(prims: &'a [Prim], text: &str) -> Option<&'a [Prim]> {
        (0..prims.len()).find_map(|i| {
            let mut got = String::new();
            for (j, p) in prims.iter().enumerate().skip(i) {
                if p.kind != 1 || !text.starts_with(&format!("{got}{}", p.text)) {
                    return None;
                }
                got.push_str(p.text.as_str());
                if got == text {
                    return Some(&prims[i..=j]);
                }
            }
            None
        })
    }

    /// The path `text` became, its letters' outlines (visor::bend_text): the
    /// path keeps the text it was.
    fn outlined<'a>(prims: &'a [Prim], text: &str) -> Option<&'a Prim> {
        prims.iter().find(|p| p.kind == 2 && p.text == text)
    }

    /// The bent list's pips of a running agent hop in place, on a timer,
    /// under a drag too: the picture is then as one drawn at that moment.
    /// Not with the overlay hidden.
    #[test]
    fn a_running_agents_pips_hop_in_place() {
        let mut a = hud_app("bend-hop", (700, 400));
        let mut s = snap();
        s["rows"][1]["daemons"] = json!([
            { "id": "x", "kind": "agent", "since": NOW },
            { "id": "y", "kind": "shell", "since": NOW }
        ]);
        let t = NOW - NOW.rem_euclid(550);
        let at = |a: &mut App, now_ms: i64| {
            let q = crate::card::quest_list(
                &crate::card::QuestsIn {
                    snap: &s,
                    now_ms,
                    opacity: 1.0,
                    scale: 1.0,
                    cap_h: 900.0,
                    signs: &Default::default(),
                    still: false,
                    new_at: None,
                    opening: None,
                },
                &a.m,
            );
            let size = (q.w.ceil() as i32, q.h.ceil() as i32);
            let corner = (1920 - size.0 - 16, 60);
            a.bend(QUESTS, q.prims, size, corner, None, &|_, _| false)
                .prims
        };
        let down = at(&mut a, t);
        // the cell and its glow
        assert_eq!(down.iter().filter(|p| p.hops).count(), 4);
        // the pips alone: the clocks wait for the tick
        let is = |a: &App, want: &[Prim]| {
            let now = prims_of(a, QUESTS);
            now.len() == want.len()
                && now
                    .iter()
                    .zip(want)
                    .filter(|(p, q)| p.hops || q.hops)
                    .all(|(p, q)| scene::same(p, q))
        };
        // on a window that is painted, a strip of it is painted anew
        let (sc, win) = scene::golden::scene();
        scene::show(&sc, down.clone());
        let anew = scene::golden::kept(&sc, &win, 420, 400, || scene::hop(&sc, HOP_LIFT));
        assert!(anew.0 <= 14 && anew.1 <= 26, "the pip alone: {anew:?}");
        // the texts a minute on, at a Windows display scale each
        let later = at(&mut a, t + 60_030);
        for scale_factor in [1.0, 1.25, 1.5] {
            win.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor });
            scene::show(&sc, down.clone());
            scene::golden::kept(&sc, &win, 630, 600, || scene::hop(&sc, HOP_LIFT));
            scene::golden::kept(&sc, &win, 630, 600, || scene::hop(&sc, 0.6));
            scene::golden::kept(&sc, &win, 630, 600, || scene::show(&sc, later.clone()));
        }
        scene::show(&a.scenes[QUESTS], down.clone());
        a.shown = false;
        a.marks_next();
        assert!(!a.marks_timer.running(), "hidden");
        a.shown = true;
        a.marks_next();
        assert!(a.marks_timer.running());
        a.drag = Some(crate::app::pointer::Drag::Move {
            mx: 0,
            my: 0,
            x: 0,
            y: 0,
        });
        for ms in [150, 400, 500] {
            crate::ui::freeze_clock(Some(t + ms));
            a.marks_step();
            assert!(lift(t + ms) > 0.0);
            let want = at(&mut a, t + ms);
            assert!(!is(&a, &down) && is(&a, &want), "{ms}");
        }
        assert!(a.marks_timer.running(), "till it is hidden");
        a.shown = false;
        a.marks_step();
        assert!(!a.marks_timer.running(), "hidden since");
    }

    /// The quest list at the right edge is bent: a row's title is split into
    /// runs that step, the window has grown past its box and is held inside
    /// the work area, and a point on a bent row finds the row.
    #[test]
    fn the_quests_at_the_right_edge_are_bent_held_in_and_found() {
        let a = hud_app("bend-quests", (700, 400));
        let prims = prims_of(&a, QUESTS);
        // a title the visor bends is its letters' outlines, sheared
        // (glyphs.rs): no text of it is left
        for title in ["Draw the map of the harbour", "Balance the books"] {
            assert!(runs(&prims, title).is_none(), "{title}: no text left");
            assert!(outlined(&prims, title).is_some(), "{title}: outlines");
        }
        let (at, size) = (a.bent_at[QUESTS].unwrap(), a.sizes[QUESTS]);
        let flat = crate::card::quest_list(
            &crate::card::QuestsIn {
                snap: &a.snap,
                now_ms: NOW,
                opacity: 1.0,
                scale: 1.0,
                cap_h: 1040.0 - hud::QUEST_TOP - hud::QUEST_MARGIN,
                signs: &Default::default(),
                still: true,
                new_at: None,
                opening: None,
            },
            &a.m,
        );
        assert!(size.1 > flat.h.ceil() as i32, "grown for the bend");
        assert_eq!(size.0, flat.w.ceil() as i32, "x is left alone");
        // inside the work area, in from the right edge by the margin
        let margin = hud::QUEST_MARGIN as i32;
        assert_eq!(at.0 + size.0, 1920 - margin);
        assert!(at.1 >= margin && at.1 + size.1 <= 1040 - margin, "{at:?}");
        // the point on each bent title finds its row
        let mut a = a;
        a.pos[QUESTS] = at;
        a.visible[QUESTS] = true;
        let es = a.entries();
        assert_eq!(es.len(), 4);
        for (key, title) in [
            ("a", "Draw the map of the harbour"),
            ("b", "Cast the blade"),
            ("c", "Answer the smith"),
            ("d", "Balance the books"),
        ] {
            let p = outlined(&prims, title)
                .or_else(|| runs(&prims, title).map(|r| &r[r.len() / 2]))
                .unwrap_or_else(|| panic!("{title}: drawn"));
            let pt = (
                at.0 + (p.x + p.w / 2.0) as i32,
                at.1 + (p.y + p.h / 2.0) as i32,
            );
            let hit: Vec<&str> = es
                .iter()
                .filter(|e| e.rect.holds(pt.0, pt.1))
                .map(|e| e.key.as_str())
                .collect();
            assert_eq!(hit, [key], "{title}: {pt:?}");
        }
    }

    /// The gauge window at the top left would have been carried off the top
    /// of the work area by the bend: it is moved back in and bent again.
    #[test]
    fn the_gauges_at_the_top_left_stay_on_screen() {
        let a = hud_app("bend-gauges", (700, 400));
        let (at, size) = (a.bent_at[GAUGE].unwrap(), a.sizes[GAUGE]);
        let margin = hud::GAUGE_MARGIN as i32;
        assert!(at.0 >= margin && at.1 >= margin, "{at:?}");
        assert!(at.1 + size.1 <= 1040 - margin, "{at:?} {size:?}");
        let prims = prims_of(&a, GAUGE);
        assert!(prims.iter().any(|p| p.kind == 1), "drawn");
        assert!(
            prims
                .iter()
                .all(|p| p.y >= 0.0 && p.y + p.h <= size.1 as f32 + 0.5),
            "inside its own window"
        );
        // unheld, the same picture would stand off the screen's top
        let g = hud::gauges(
            &hud::GaugesIn {
                snap: &a.snap,
                c: &hud::Colours::of(crate::look::look("dark"), &a.anim.skin().manifest.colours),
                now_ms: NOW,
                wall: &crate::clock::local_wall,
                opacity: 1.0,
                fx: &crate::bars::Fx::default(),
                scale: 1.0,
                open: false,
            },
            &a.m,
        );
        let corner = hud::gauge_corner(rect_of(a.work), 1.0);
        let free = a.bend(
            GAUGE,
            g.prims,
            (g.w as i32, g.h as i32),
            corner,
            None,
            &|_, _| false,
        );
        assert!(free.origin.1 < hud::GAUGE_TOP as i32, "{:?}", free.origin);
        assert!(at.1 >= hud::GAUGE_TOP as i32 - 1, "{at:?}");
        // its card is found where it is bent: inside the window
        for it in &a.gauge_items {
            let [x, y, w, h] = it.rect;
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= f64::from(size.0) && y + h <= f64::from(size.1),
                "{}: {:?}",
                it.key,
                it.rect
            );
        }
    }

    /// Panel view is as it was: no visor, no growth, the picture as drawn.
    #[test]
    fn panel_view_is_not_bent() {
        let mut a = hud_app("bend-panel", (700, 400));
        a.hud_shown = false;
        let flat = vec![scene::rect(0.0, 0.0, 100.0, 40.0, 0.0, 0xFF112233, 0, 0.0)];
        let b = a.bend(
            QUESTS,
            flat.clone(),
            (100, 40),
            (1800, 130),
            Some((4, 1000)),
            &|_, _| false,
        );
        assert_eq!(b.at, [0]);
        let pos = |p: &Prim| (p.kind, p.x, p.y, p.w, p.h);
        assert_eq!(b.prims.iter().map(pos).collect::<Vec<_>>(), [pos(&flat[0])]);
        assert_eq!((b.origin, b.size, b.grow), ((1800, 130), (100, 40), (0, 0)));
        assert_eq!(b.rect([1.0, 2.0, 3.0, 4.0]), [1.0, 2.0, 3.0, 4.0]);
        // nor before the monitor is known
        a.hud_shown = true;
        a.monitor = RECT::default();
        let b = a.bend(
            QUESTS,
            flat.clone(),
            (100, 40),
            (1800, 130),
            None,
            &|_, _| false,
        );
        assert_eq!((b.prims.len(), b.grow), (1, (0, 0)));
    }

    /// The character is art and is not bent: its prim comes through as it
    /// was drawn, only found at another index, and the stage's window is
    /// grown for the tags and the outline that were.
    #[test]
    fn the_mascot_is_untouched_and_its_index_steps() {
        let mut a = hud_app("bend-mascot", (20, 300));
        // a text before the character, long enough to be cut into runs: in
        // the symbol face, which is never outlined (visor::bend_text)
        let mut st = a.stage_flat.take().expect("the flat stage");
        st.prims.insert(
            0,
            scene::text(
                0.0,
                20.0,
                400.0,
                16.0,
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
                0xFFFF_FFFF,
                scene::Font::new(12.0).symbol(),
                false,
                1,
                0,
            ),
        );
        st.mascot = st.mascot.map(|i| i + 1);
        a.stage_flat = Some(st);
        a.put_stage((20, 300));
        let flat = a.stage_flat.as_ref().expect("the flat stage");
        let was = flat.mascot.expect("a mascot");
        let now = a.built.as_ref().and_then(|b| b.mascot).expect("still");
        let prims = prims_of(&a, PANEL);
        assert!(now > was, "{was} -> {now}");
        let (f, p) = (&flat.prims[was], &prims[now]);
        assert_eq!(p.kind, 4);
        assert_eq!((p.x, p.w, p.h, &p.text), (f.x, f.w, f.h, &f.text));
        // moved down with the window's growth upward, nothing more
        let up = a.stage_pad.0 as f32;
        assert_eq!(p.y, f.y + up);
        // the character's hit is whole too, and its region
        let hit = prims.iter().find(|p| p.kind == 3).expect("the hit");
        let flat_hit = flat.prims.iter().find(|p| p.kind == 3).unwrap();
        assert_eq!(
            (hit.x, hit.y, hit.w, hit.h),
            (flat_hit.x, flat_hit.y + up, flat_hit.w, flat_hit.h)
        );
        assert_eq!(
            a.sizes[PANEL],
            (flat.w as i32, flat.h as i32),
            "the box is logical"
        );
        assert_eq!(
            a.panel_win().1.1,
            a.sizes[PANEL].1 + a.stage_pad.0 + a.stage_pad.1
        );
        // mascot_at stays the stage's own
        assert_eq!(a.built.as_ref().unwrap().mascot_at, Some(flat.character));
    }

    /// Drawn the box for the golden: the bent window's prims on a ground,
    /// as the window is.
    fn golden(a: &App, win: usize, name: &str) {
        let (sc, w) = scene::golden::scene();
        let (gw, gh) = (a.sizes[win].0 as u32 + 16, a.sizes[win].1 as u32 + 16);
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
        prims.extend(crate::fade::layer(&prims_of(a, win), 1.0, (8.0, 8.0)));
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &w, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    /// The quest list at the right edge, bent: rows curve toward the
    /// monitor's middle, text in steps.
    #[test]
    fn golden_hud_quests_visor() {
        let a = hud_app("bend-golden-quests", (700, 400));
        golden(&a, QUESTS, "hud-quests-visor");
    }

    /// The gauge window at the top left, bent and held on screen.
    #[test]
    fn golden_hud_gauges_visor() {
        let a = hud_app("bend-golden-gauges", (700, 400));
        golden(&a, GAUGE, "hud-gauges-visor");
    }

    /// The speech box at the bottom, left of centre, bent for where it
    /// stands. The box plays its appear in 30 Hz steps from the wall
    /// clock (App::motion_now): the clock stands still here, a second
    /// in, so the picture is the whole line's whatever the PC's load.
    #[test]
    fn golden_hud_say_visor() {
        crate::ui::freeze_clock(Some(crate::ui::epoch_ms()));
        let mut a = hud_app("bend-golden-say", (250, 416));
        a.set_say(Some(Content {
            key: "line:x".into(),
            label: "Mira".into(),
            text: "The forge is cold again, and the smith wants an answer about the steel.".into(),
            ..Content::default()
        }));
        a.say.turn -= 1000;
        let (x, y) = a.pos[PANEL];
        let r = Rect::new(x, y, a.sizes[PANEL].0, a.sizes[PANEL].1);
        let at = a.say_layout(r).expect("the box shows");
        assert!(at.1 + a.sizes[SAY].1 <= 1040, "{at:?}");
        golden(&a, SAY, "hud-say-visor");
    }
}
