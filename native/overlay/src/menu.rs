// The menu of both views (trayicon::menu_spec), drawn by the overlay itself
// in the settings box's look the box had before it went: the panel's
// ground in a rounded edge, Segoe UI at 11, the row under the pointer or
// the keys lit in the bar's hover colour, a tick or a dot in the accent in
// a gutter on the left, an accelerator after a tab and a submenu's arrow
// in the dim colour on the right. Character view's is the game's map popup
// instead (Look "hud"): a dark plate edged in dim red, its foot's right
// corner cut, a thin strip down its left, the lit row a red plate cut the
// same way, a submenu's arrow the outline triangle of the cards' folds. Pure: what one level draws and where its
// rows are, in its own logical pixels, where a level goes on the screen,
// and which row a key moves to; app/popup.rs puts each level on a window
// of its own and acts on the rows.

use slint::winit_030::winit;

use crate::art::{self, Shape, Xf};
use crate::look::Look;
use crate::model::Rect;
use crate::scene::{self, Draw, Font, Measure, Prim};
use crate::trayicon::Item;

/// The levels a menu opens to, each on a window of its own: the top and a
/// submenu (Skin's packs, the snoozed chats, a row's Snooze lengths).
pub const LEVELS: usize = 2;
/// How far in from the window's side the rows sit: the edge and the pad
/// inside it.
pub const INSET: f64 = EDGE + PAD;

const FONT: Font = Font::new(11.0);
const EDGE: f64 = 1.0;
const PAD: f64 = 4.0;
/// The column of the tick or the dot, left of the words.
const GUTTER: f64 = 22.0;
/// Between the words and an accelerator.
const GAP: f64 = 24.0;
/// Right of the words, where a submenu's arrow goes.
const TAIL: f64 = 22.0;
const SEP_H: f64 = 9.0;
const MIN_W: f64 = 120.0;
// Character view's: the strip down the left, its gap to the plate, and the
// cuts of the plate and of the lit row (the popup's 14 px and the list
// entry's 12 on a plate 270 wide, at the menu's text size)
const STRIP: f64 = 4.0;
const STRIP_GAP: f64 = 2.0;
const CUT: f64 = 8.0;
const ROW_CUT: f64 = 5.0;

/// One level as drawn: its prims, its size, and each item's row, a
/// separator's included, [x, y, w, h].
pub struct Built {
    pub prims: Vec<Prim>,
    pub w: f64,
    pub h: f64,
    pub rows: Vec<[f64; 4]>,
}

/// An item's words and its accelerator, the text after a tab.
fn split(it: &Item) -> (&str, &str) {
    it.text.split_once('\t').unwrap_or((&it.text, ""))
}

fn font(it: &Item) -> Font {
    if it.bold { FONT.weight(700) } else { FONT }
}

/// `items` as one level, the row `lit` in the hover colour.
pub fn build(items: &[Item], look: &Look, lit: Option<usize>, m: &dyn Measure) -> Built {
    let hud = look.name == "hud";
    // where the plate starts, past the strip
    let lead = if hud { STRIP + STRIP_GAP } else { 0.0 };
    let lh = m.size("Ag", FONT, None, 0).1;
    let row_h = lh + 9.0;
    let (mut words, mut keys) = (0.0f64, 0.0f64);
    for it in items.iter().filter(|i| !i.name.is_empty()) {
        let (w, k) = split(it);
        words = words.max(m.size(w, font(it), None, 0).0);
        if !k.is_empty() {
            keys = keys.max(m.size(k, FONT, None, 0).0);
        }
    }
    let keys_w = if keys > 0.0 { GAP + keys } else { 0.0 };
    let w = lead + (2.0 * INSET + GUTTER + words.ceil() + keys_w.ceil() + TAIL).max(MIN_W);
    let mut rows = Vec::new();
    let mut y = INSET;
    for it in items {
        let h = if it.name.is_empty() { SEP_H } else { row_h };
        rows.push([lead + INSET, y, w - lead - 2.0 * INSET, h]);
        y += h;
    }
    let h = y + INSET;
    let mut d = Draw::new(1.0);
    let (panel, edge) = (look.argb("panel"), look.argb("edge"));
    if hud {
        // drawn on the pixels' middles, as every cut plate
        for (x, w, cut) in [(0.0, STRIP, 0.0), (lead, w - lead, CUT)] {
            let s = art::chamfer(x + 0.5, 0.5, w - 1.0, h - 1.0, 0.0, 0.0, cut, 0.0);
            d.add_opt(scene::path(&s, panel, edge, EDGE, false, false));
        }
    } else {
        d.border(0.0, 0.0, w, h, 6.0, panel, edge, EDGE);
    }
    let (text, dim, accent) = (look.argb("text"), look.argb("dim"), look.argb("accent"));
    // the game greys an unlit slot in its red: the dim cyan is too near the
    // lit one to say a row takes nothing
    let off = if hud { look.argb("faint") } else { dim };
    for (r, (it, &[x, y, rw, rh])) in items.iter().zip(&rows).enumerate() {
        if it.name.is_empty() {
            let ly = (y + rh / 2.0).floor();
            d.add(scene::rect(x + 4.0, ly, rw - 8.0, 1.0, 0.0, edge, 0, 0.0));
            continue;
        }
        if lit == Some(r) && hud {
            let s = art::chamfer(x + 0.5, y + 0.5, rw - 1.0, rh - 1.0, 0.0, 0.0, ROW_CUT, 0.0);
            let (fill, trim) = (look.argb("hover"), look.argb("trim"));
            d.add_opt(scene::path(&s, fill, trim, 1.0, false, false));
        } else if lit == Some(r) {
            d.add(scene::rect(x, y, rw, rh, 4.0, look.argb("hover"), 0, 0.0));
        }
        let cy = y + rh / 2.0;
        if it.checked && it.radio {
            d.add(scene::rect(
                x + GUTTER / 2.0 - 3.0,
                cy - 3.0,
                6.0,
                6.0,
                3.0,
                accent,
                0,
                0.0,
            ));
        } else if it.checked {
            let tick =
                Shape::parse("M0,3.5 L3,6.5 L9,0.5").xf(Xf::at(x + GUTTER / 2.0 - 4.5, cy - 3.5));
            d.add_opt(scene::path(&tick, 0, accent, 1.4, true, true));
        }
        let (words_s, keys_s) = split(it);
        let ty = y + (rh - lh) / 2.0;
        let colour = if it.grayed { off } else { text };
        let tx = x + GUTTER;
        d.add(scene::text(
            tx,
            ty,
            words.ceil(),
            lh,
            words_s,
            colour,
            font(it),
            false,
            1,
            0,
        ));
        if !keys_s.is_empty() {
            let kx = x + rw - TAIL - keys.ceil();
            d.add(scene::text(
                kx,
                ty,
                keys.ceil(),
                lh,
                keys_s,
                dim,
                FONT,
                false,
                1,
                2,
            ));
        }
        if !it.sub.is_empty() && hud {
            let at = (x + rw - TAIL / 2.0, cy);
            crate::card::fold_mark(&mut d, at, (1.0, 0.0), 7.5, dim, 0);
        } else if !it.sub.is_empty() {
            let arrow =
                Shape::parse("M0,0 L3.5,4 L0,8").xf(Xf::at(x + rw - TAIL / 2.0 - 2.0, cy - 4.0));
            d.add_opt(scene::path(&arrow, 0, dim, 1.2, true, true));
        }
        d.add(scene::hit(
            &format!("menu:{r}"),
            x,
            y,
            rw,
            rh,
            4.0,
            scene::ARROW,
            0,
        ));
    }
    Built {
        prims: d.prims,
        w,
        h,
        rows,
    }
}

/// `v` kept in lo..=hi, lo winning where the range is empty: a menu
/// taller than its screen keeps its top on it.
fn clamp(v: i32, lo: i32, hi: i32) -> i32 {
    v.min(hi).max(lo)
}

/// The top level's corner for `at`, screen pixels: the pointer, a rect of
/// no size (the menu's top left there), or a button (under it, its left
/// edges level). Flipped above it, or onto its right edge, where the work
/// area has no room below or right, and kept inside the area.
pub fn place_at(at: Rect, size: (i32, i32), work: Rect) -> (i32, i32) {
    let x = if at.x + size.0 > work.right() {
        at.right() - size.0
    } else {
        at.x
    };
    let y = if at.bottom() + size.1 > work.bottom() {
        at.y - size.1
    } else {
        at.bottom()
    };
    (
        clamp(x, work.x, work.right() - size.0),
        clamp(y, work.y, work.bottom() - size.1),
    )
}

/// A submenu's corner beside its head: right of the menu it opens from
/// (`parent`), its first row level with the head's top (`row_y`; `inset`
/// the rows' own from the window's top), else left of that menu where the
/// work area has no room right; kept inside the area.
pub fn place_sub(parent: Rect, row_y: i32, inset: i32, size: (i32, i32), work: Rect) -> (i32, i32) {
    let x = if parent.right() + size.0 > work.right() {
        parent.x - size.0
    } else {
        parent.right()
    };
    (
        clamp(x, work.x, work.right() - size.0),
        clamp(row_y - inset, work.y, work.bottom() - size.1),
    )
}

/// A key the menu takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Home,
    End,
}

impl Key {
    /// The drive's word for it (`menu-key <word>`).
    pub fn named(s: &str) -> Option<Key> {
        Some(match s {
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "enter" => Key::Enter,
            "esc" => Key::Esc,
            "home" => Key::Home,
            "end" => Key::End,
            _ => return None,
        })
    }
}

/// A key press the menu takes, by place: the arrows, Enter, Esc, Home and
/// End.
pub fn key(e: &winit::event::KeyEvent) -> Option<Key> {
    match (e.state, e.physical_key) {
        (winit::event::ElementState::Pressed, winit::keyboard::PhysicalKey::Code(c)) => key_of(c),
        _ => None,
    }
}

fn key_of(c: winit::keyboard::KeyCode) -> Option<Key> {
    use winit::keyboard::KeyCode as K;
    Some(match c {
        K::ArrowUp => Key::Up,
        K::ArrowDown => Key::Down,
        K::ArrowLeft => Key::Left,
        K::ArrowRight => Key::Right,
        K::Enter | K::NumpadEnter => Key::Enter,
        K::Escape => Key::Esc,
        K::Home => Key::Home,
        K::End => Key::End,
        _ => return None,
    })
}

/// A row the keys stop on: an item, not a separator, not greyed.
fn takes(it: &Item) -> bool {
    !it.name.is_empty() && !it.grayed
}

/// The row the keys go to from `from`, down or up, round past either end;
/// from none, the first or the last. None with no row to stop on.
pub fn step(items: &[Item], from: Option<usize>, down: bool) -> Option<usize> {
    let n = items.len();
    let Some(f) = from.filter(|&f| f < n) else {
        return if down { first(items) } else { last(items) };
    };
    (1..=n)
        .map(|k| if down { (f + k) % n } else { (f + n - k) % n })
        .find(|&r| takes(&items[r]))
}

pub fn first(items: &[Item]) -> Option<usize> {
    items.iter().position(takes)
}

pub fn last(items: &[Item]) -> Option<usize> {
    items.iter().rposition(takes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;

    fn it(name: &'static str, text: &str) -> Item {
        Item {
            name,
            text: text.into(),
            verb: name.into(),
            ..Default::default()
        }
    }

    fn sample() -> Vec<Item> {
        vec![
            Item {
                bold: true,
                ..it("console", "Open queue")
            },
            Item::default(),
            Item {
                radio: true,
                checked: true,
                ..it("panel-view", "Panel view\tCtrl+Alt+Shift+D")
            },
            Item {
                sub: vec![it("a", "A")],
                ..it("skin", "Skin")
            },
            Item {
                grayed: true,
                ..it("version", "Version")
            },
            Item {
                checked: true,
                ..it("crash", "Crash")
            },
        ]
    }

    /// The rows one under another inside the edge and the pad - a
    /// separator 9 tall, an item the line and 9 - and the width the words,
    /// the gutter, the accelerator after its gap and the arrow's room.
    #[test]
    fn a_level_is_as_wide_as_its_words_and_as_tall_as_its_rows() {
        let b = build(&sample(), look("dark"), None, &Fixed);
        // Fixed: 5.5 a character at 11, a line 15
        let words = (10.0f64 * 5.5).ceil();
        let keys = (16.0f64 * 5.5).ceil();
        assert_eq!(b.w, 2.0 * INSET + GUTTER + words + GAP + keys + TAIL);
        assert_eq!(b.rows.len(), 6);
        assert_eq!(b.rows[0], [5.0, 5.0, b.w - 10.0, 24.0]);
        assert_eq!(b.rows[1], [5.0, 29.0, b.w - 10.0, 9.0]);
        assert_eq!(b.rows[2][1], 38.0);
        assert_eq!(b.h, 5.0 + 5.0 * 24.0 + 9.0 + 5.0);
        // a short level is the least width
        assert_eq!(build(&[it("a", "A")], look("dark"), None, &Fixed).w, MIN_W);
    }

    /// What each item draws: bold in 700, a dot for a radio, a tick for a
    /// check, both in the accent; greyed in the dim colour; the
    /// accelerator right-aligned in dim; an arrow on a submenu's head; the
    /// lit row in hover, round 4; a hit on each item, none on a separator.
    #[test]
    fn a_level_draws_the_ticks_the_dots_and_the_lit_row_in_its_colours() {
        let l = look("light");
        let b = build(&sample(), l, Some(3), &Fixed);
        let texts: Vec<&Prim> = b.prims.iter().filter(|p| p.kind == 1).collect();
        let by = |s: &str| *texts.iter().find(|p| p.text == s).unwrap();
        let argb = |p: &Prim| p.fill.as_argb_encoded();
        assert_eq!(by("Open queue").weight, 700);
        assert_eq!(by("Skin").weight, 400);
        assert_eq!(argb(by("Version")), l.argb("dim"));
        assert_eq!(argb(by("Skin")), l.argb("text"));
        let key = by("Ctrl+Alt+Shift+D");
        assert_eq!((key.align, argb(key)), (2, l.argb("dim")));
        let dot = b
            .prims
            .iter()
            .find(|p| p.kind == 0 && p.radius == 3.0)
            .unwrap();
        assert_eq!((dot.w, argb(dot)), (6.0, l.argb("accent")));
        let paths: Vec<&Prim> = b.prims.iter().filter(|p| p.kind == 2).collect();
        // the tick and the arrow, one each
        assert_eq!(paths.len(), 2);
        assert!(
            paths
                .iter()
                .any(|p| p.stroke.as_argb_encoded() == l.argb("accent"))
        );
        assert!(
            paths
                .iter()
                .any(|p| p.stroke.as_argb_encoded() == l.argb("dim"))
        );
        let lit = b
            .prims
            .iter()
            .find(|p| p.kind == 0 && p.radius == 4.0)
            .unwrap();
        assert_eq!(argb(lit), l.argb("hover"));
        assert_eq!((lit.y, lit.h), (b.rows[3][1] as f32, b.rows[3][3] as f32));
        let hits: Vec<&str> = b
            .prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(hits, ["menu:0", "menu:2", "menu:3", "menu:4", "menu:5"]);
        // nothing lit, no hover rect
        let b = build(&sample(), l, None, &Fixed);
        assert!(!b.prims.iter().any(|p| p.kind == 0 && p.radius == 4.0));
    }

    /// The keys stop on items only, past separators and greyed ones, and
    /// go round; from none, Down the first and Up the last.
    #[test]
    fn the_keys_skip_separators_and_greyed_items_and_go_round() {
        let items = sample();
        assert_eq!(first(&items), Some(0));
        assert_eq!(last(&items), Some(5));
        assert_eq!(step(&items, None, true), Some(0));
        assert_eq!(step(&items, None, false), Some(5));
        assert_eq!(step(&items, Some(0), true), Some(2));
        assert_eq!(step(&items, Some(3), true), Some(5));
        assert_eq!(step(&items, Some(5), true), Some(0));
        assert_eq!(step(&items, Some(0), false), Some(5));
        assert_eq!(step(&items, Some(2), false), Some(0));
        assert_eq!(step(&[Item::default()], None, true), None);
    }

    #[test]
    fn the_menu_takes_the_arrows_enter_esc_home_and_end() {
        use winit::keyboard::KeyCode as K;
        assert_eq!(key_of(K::ArrowLeft), Some(Key::Left));
        assert_eq!(key_of(K::ArrowRight), Some(Key::Right));
        assert_eq!(key_of(K::NumpadEnter), Some(Key::Enter));
        assert_eq!(key_of(K::Escape), Some(Key::Esc));
        assert_eq!(key_of(K::Home), Some(Key::Home));
        assert_eq!(key_of(K::KeyA), None);
        assert_eq!(Key::named("esc"), Some(Key::Esc));
        assert_eq!(Key::named("tab"), None);
    }

    /// The top level below and right of the pointer, flipped above or
    /// left where the work area ends, and kept on it.
    #[test]
    fn the_menu_opens_at_the_pointer_and_flips_to_stay_on_the_screen() {
        let work = Rect::new(0, 0, 1000, 800);
        let at = |x, y| Rect::new(x, y, 0, 0);
        assert_eq!(place_at(at(100, 100), (200, 300), work), (100, 100));
        assert_eq!(place_at(at(900, 100), (200, 300), work), (700, 100));
        assert_eq!(place_at(at(100, 700), (200, 300), work), (100, 400));
        assert_eq!(place_at(at(900, 790), (200, 300), work), (700, 490));
        // flipped off the area's far side: kept on it
        assert_eq!(
            place_at(at(50, 100), (200, 300), Rect::new(0, 0, 220, 800)),
            (0, 100)
        );
        // taller than the area: its top on it
        assert_eq!(place_at(at(100, 100), (200, 900), work), (100, 0));
        // a screen left of the main one
        let left = Rect::new(-1920, 0, 1920, 1040);
        assert_eq!(place_at(at(-10, 50), (200, 300), left), (-210, 50));
    }

    /// A row's menu opens under its button, left edges level, flipped above
    /// the button or onto its right edge where the area has no room.
    #[test]
    fn the_row_menu_opens_under_its_button_and_flips_above_it() {
        let work = Rect::new(0, 0, 1000, 800);
        let button = |x, y| Rect::new(x, y, 30, 40);
        assert_eq!(place_at(button(100, 100), (200, 300), work), (100, 140));
        assert_eq!(place_at(button(100, 700), (200, 300), work), (100, 400));
        assert_eq!(place_at(button(900, 100), (200, 300), work), (730, 140));
        assert_eq!(place_at(button(900, 700), (200, 300), work), (730, 400));
    }

    /// A submenu right of its menu, its first row level with the head's,
    /// left of it with no room right, and pulled up off the area's foot.
    #[test]
    fn a_submenu_opens_beside_its_head_and_flips_left_off_the_edge() {
        let work = Rect::new(0, 0, 1000, 800);
        let parent = Rect::new(100, 100, 200, 400);
        assert_eq!(place_sub(parent, 150, 5, (180, 120), work), (300, 145));
        let parent = Rect::new(700, 100, 200, 400);
        assert_eq!(place_sub(parent, 150, 5, (180, 120), work), (520, 145));
        assert_eq!(place_sub(parent, 750, 5, (180, 120), work), (520, 680));
    }

    /// Character view's level: the plate past its strip, cut at its foot,
    /// no rounded box and no rounded bar; the lit row a red plate edged as
    /// the frame's trim; a greyed row in the idle red. As tall as the
    /// panel's, wider by the strip and its gap.
    #[test]
    fn character_views_level_is_a_cut_plate_by_a_strip() {
        let l = crate::look::hud_card();
        let (b, p) = (
            build(&sample(), l, Some(3), &Fixed),
            build(&sample(), look("dark"), Some(3), &Fixed),
        );
        let lead = STRIP + STRIP_GAP;
        assert_eq!((b.w, b.h), (p.w + lead, p.h));
        for (hud, plain) in b.rows.iter().zip(&p.rows) {
            assert_eq!(*hud, [plain[0] + lead, plain[1], plain[2], plain[3]]);
        }
        assert!(
            !b.prims
                .iter()
                .any(|p| p.kind == 0 && (p.radius == 6.0 || p.radius == 4.0)),
            "nothing rounded but the dot"
        );
        let filled = |c: &str| {
            b.prims
                .iter()
                .filter(|p| p.kind == 2 && p.fill.as_argb_encoded() == l.argb(c))
                .count()
        };
        assert_eq!((filled("panel"), filled("hover")), (2, 1));
        let version = b.prims.iter().find(|p| p.text == "Version").unwrap();
        assert_eq!(version.fill.as_argb_encoded(), l.argb("faint"));
        let hits = |b: &Built| b.prims.iter().filter(|p| p.kind == 3).count();
        assert_eq!(hits(&b), hits(&p));
    }

    /// `items` as one level in `theme` ("hud" for Character view's), checked
    /// against the golden `name`.
    fn shot(name: &str, theme: &str, items: &[Item], lit: Option<usize>) {
        let (scene, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene);
        let l = if theme == "hud" {
            crate::look::hud_card()
        } else {
            look(theme)
        };
        let b = build(items, l, lit, &m);
        let (w, h) = (b.w.ceil() as u32, b.h.ceil() as u32);
        scene::show(&scene, b.prims);
        let rgb = scene::golden::render(&scene, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    /// The menu as the tray builds it, its top level, or the submenu named
    /// `sub` ("" for the top) as a level of its own.
    fn golden(name: &str, theme: &str, sub: &str, lit: Option<usize>) {
        let pack = |id: &str, name: &str| crate::skin::Pack {
            id: id.into(),
            name: name.into(),
            version: "1.0.0".into(),
            broken: None,
        };
        let packs = [pack("default", "Default"), pack("mini", "Mini")];
        let items = crate::trayicon::menu_spec(&crate::trayicon::MenuIn {
            tray: true,
            queue_up: false,
            ask: None,
            scene_on: false,
            version: "0.11.32",
            hotkey_text: "Ctrl+Alt+Shift+O",
            hotkey_held: true,
            skins: &packs,
            skin_on: "default",
            disguised: true,
            snoozed: &[],
            now_ms: 0,
        });
        let items = if sub.is_empty() {
            items
        } else {
            items.into_iter().find(|i| i.name == sub).unwrap().sub
        };
        shot(name, theme, &items, lit);
    }

    /// The whole top level, Panel view dotted, the chord in its column,
    /// Open queue bold, Skin's arrow, Settings... below it.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn golden_menu_dark() {
        golden("menu-dark", "dark", "", Some(0));
    }

    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn golden_menu_light() {
        golden("menu-light", "light", "", Some(2));
    }

    /// Character view's, the row under the pointer a red plate.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn golden_menu_hud() {
        golden("menu-hud", "hud", "", Some(3));
    }

    /// Skin's submenu as it opens: the packs as radios, the one on show
    /// dotted and lit.
    #[test]
    fn golden_menu_skin_head_lit() {
        if crate::app::PANEL_ONLY {
            return; // a panel-only menu has no Skin
        }
        golden("menu-skin-lit", "dark", "skin", Some(0));
    }

    /// A row's menu in the dark look: a live idle unread chat, so every
    /// item is on; Snooze, a head with its arrow, lit.
    #[test]
    fn golden_menu_row() {
        let row = serde_json::json!({
            "key": "s:1", "kind": "session", "provider": "claude", "status": "idle",
            "where": "vscode", "unread": true, "tab": false,
            "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w",
        });
        shot(
            "menu-row",
            "dark",
            &crate::trayicon::row_menu(&row),
            Some(1),
        );
    }
}
