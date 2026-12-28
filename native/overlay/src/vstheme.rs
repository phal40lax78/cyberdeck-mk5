// The theme "vscode": the overlay follows VS Code's colour theme. The
// extension writes what the theme is to data/vscode-theme.json
// (extension/theme.js); the panel, the console and Settings each read it
// here and build their look (look.rs) and their kit palette (kit/mod.rs)
// from it. Character view keeps its own colours.
//
// A theme gives a handful of colours, some of them dim, so none is taken as
// given: every text is held to a contrast on the theme's own ground and on
// its surface, and a state keeps the hue it has on the stock looks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use crate::kit::{self, Palette};
use crate::look::{self, Look};

pub struct VsTheme {
    pub look: &'static Look,
    pub palette: &'static Palette,
}

/// Where there is no file: the stock dark.
static STOCK: VsTheme = VsTheme {
    look: &look::DARK,
    palette: &kit::DARK,
};

/// A file's time and length.
type Stamp = (Option<SystemTime>, u64);

#[derive(Default)]
struct Cache {
    /// the file last read, its stamp then, and the answer
    last: Option<(PathBuf, Stamp, &'static VsTheme)>,
    /// every theme seen, by its file's text
    seen: HashMap<String, &'static VsTheme>,
}

thread_local! {
    // each window process draws on one thread
    static CACHE: RefCell<Cache> = RefCell::default();
}

/// The theme `data`'s file holds; the stock dark where there is none. One
/// stat where the file has not changed.
pub fn read(data: &Path) -> &'static VsTheme {
    CACHE.with_borrow_mut(|c| c.read(data.join("vscode-theme.json")))
}

impl Cache {
    fn read(&mut self, path: PathBuf) -> &'static VsTheme {
        let last = self
            .last
            .as_ref()
            .filter(|l| l.0 == path)
            .map(|l| (l.1, l.2));
        // a file caught unreadable (held, or half written) keeps the last
        // answer, and is read again the next time
        let kept = last.map_or(&STOCK, |l| l.1);
        let stamp = match std::fs::metadata(&path) {
            Ok(m) => (m.modified().ok(), m.len()),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                self.last = None;
                return &STOCK;
            }
            Err(_) => return kept,
        };
        if last.is_some_and(|l| l.0 == stamp) {
            return kept;
        }
        let text = std::fs::read_to_string(&path).ok();
        let Some(theme) = text.and_then(|t| self.intern(t)) else {
            return kept;
        };
        self.last = Some((path, stamp, theme));
        theme
    }

    /// The theme of a file's text, made once. A look is held as `&'static` by
    /// everything that draws (panel::Input, the chip, the card), so a theme
    /// never seen is leaked and stays, and the same text gives the same
    /// pointers, which is also how a change is told. A process sees as many
    /// as the user switches to. None for text that is not a JSON object.
    fn intern(&mut self, text: String) -> Option<&'static VsTheme> {
        if let Some(&theme) = self.seen.get(&text) {
            return Some(theme);
        }
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        v.as_object()?;
        let theme: &'static VsTheme = Box::leak(Box::new(build(&v)));
        self.seen.insert(text, theme);
        Some(theme)
    }
}

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// The look and the palette of the file's object. With no `colors`, or none
/// with a usable ground and text, the stock look of its kind.
fn build(v: &Value) -> VsTheme {
    let light = v["kind"].as_str().is_some_and(|k| k.ends_with("light"));
    let colour = |name: &str| v["colors"][name].as_str().and_then(parse);
    let (Some(background), Some(foreground)) = (colour("background"), colour("foreground")) else {
        return VsTheme {
            look: look::look(if light { "light" } else { "dark" }),
            palette: Palette::of(!light),
        };
    };

    let bg = over(background, if light { WHITE } else { BLACK });
    let dark = contrast(WHITE, bg) > contrast(BLACK, bg);
    let base: &'static Look = if dark { &look::DARK } else { &look::LIGHT };
    let solid = |name: &str| colour(name).map(|c| over(c, bg));
    // the menu, the chip and the windows write on the surface too: one far
    // from the ground (a light one on a dark theme) is brought near it, and
    // each floor is held on whichever of the two is harder to read on
    let surface = step(solid("surface").unwrap_or(bg), bg, |m| {
        contrast(m, bg) <= 1.5
    });
    let pole = if dark { WHITE } else { BLACK };
    let hard = if contrast(pole, surface) < contrast(pole, bg) {
        surface
    } else {
        bg
    };
    let up = |c: u32, floor: f64| lift(c, floor, hard, dark);

    let text = up(over(foreground, bg), 5.5);
    let dim = up(mix(text, bg, 0.30), 4.5);
    let faint = up(mix(text, bg, 0.50), 3.5);
    // a high contrast theme's; any theme or customization may set one, clear
    // or not, and elsewhere it is only the border
    let outline = solid("contrastBorder").filter(|_| {
        v["kind"].as_str().is_some_and(|k| k.starts_with("hc"))
            && colour("contrastBorder").is_some_and(|c| c >> 24 != 0)
    });
    let hc = outline.is_some();
    let accent = up(
        outline
            .or_else(|| solid("accent"))
            .unwrap_or_else(|| base.argb("accent")),
        4.5,
    );
    let on_accent = if contrast(WHITE, accent) >= contrast(BLACK, accent) {
        WHITE
    } else {
        BLACK
    };
    let line = if hc {
        accent
    } else {
        up(solid("border").unwrap_or(bg), 1.7)
    };
    // what is typed reads in its box
    let input = step(solid("input").unwrap_or(bg), bg, |m| {
        contrast(text, m) >= 4.5
    });
    // a state reads no worse than on the stock look
    let ground = base.argb("frame") | BLACK;
    let state = |own: u32| up(own, contrast(own, ground).min(5.6));

    let colors: Vec<(&'static str, u32)> = base
        .colors
        .iter()
        .map(|&(name, own)| {
            let c = match name {
                "text" => text,
                "dim" => dim,
                "faint" | "idle" | "recent" => faint,
                "project" | "normal" | "accent" => accent,
                "onAccent" => on_accent,
                "frame" => at(bg, 0xF2),
                "window" => bg,
                "panel" => at(surface, 0xF7),
                "edge" if hc => at(accent, 0x55),
                "edge" | "trim" => line,
                "track" => at(text, if dark { 0x2E } else { 0x1F }),
                "ghost" => at(text, if dark { 0x17 } else { 0x0E }),
                "hover" if hc => at(accent, 0x2E),
                "hover" => colour("hover").unwrap_or_else(|| at(text, 0x1A)),
                "select" => at(accent, if dark { 0x24 } else { 0x29 }),
                "input" => input,
                "inputEdge" => at(accent, 0x70),
                _ => state(own),
            };
            (name, c)
        })
        .collect();
    let look: &'static Look = Box::leak(Box::new(Look {
        name: "vscode",
        colors: colors.leak(),
        wash_need: base.wash_need,
        wash_work: base.wash_work,
        tray_ring: if dark {
            accent & 0x00FF_FFFF
        } else {
            base.tray_ring
        },
        double: hc && dark,
    }));

    let kit = Palette::of(dark);
    let slots: Vec<(&'static str, &'static str)> = kit
        .colors
        .iter()
        .map(|&(slot, own)| {
            let c = match slot {
                "edge" if hc => at(accent, 0x70),
                "line" if hc => at(accent, 0x4D),
                "edge" | "line" => line,
                "fill" | "link" => accent,
                "onFill" => on_accent,
                "ok" => state(kit::argb(own).as_argb_encoded()),
                "bar" => return (slot, own),
                "trim" if dark => line,
                "trim" => 0,
                _ => look.argb(slot),
            };
            (slot, &*format!("#{c:08X}").leak())
        })
        .collect();
    let palette: &'static Palette = Box::leak(Box::new(Palette {
        name: "vscode",
        colors: slots.leak(),
        head_font: kit.head_font,
        head_weight: if dark { "Normal" } else { "SemiBold" },
        rule: kit.rule,
    }));
    VsTheme { look, palette }
}

/// A colour as VS Code writes it, #RGB, #RGBA, #RRGGBB or #RRGGBBAA (the
/// alpha last), as 0xAARRGGBB; None for anything else.
fn parse(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    // from_str_radix takes a sign too
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    // one digit of the short forms, doubled
    let n = |shift: u32| ((v >> shift) & 0xF) * 0x11;
    match h.len() {
        3 => Some(BLACK | n(8) << 16 | n(4) << 8 | n(0)),
        4 => Some(n(0) << 24 | n(12) << 16 | n(8) << 8 | n(4)),
        6 => Some(BLACK | v),
        8 => Some(v.rotate_right(8)),
        _ => None,
    }
}

/// `c` at another alpha.
fn at(c: u32, alpha: u32) -> u32 {
    (c & 0x00FF_FFFF) | (alpha << 24)
}

/// `c` taken `t` of the way to `to`, opaque.
fn mix(c: u32, to: u32, t: f64) -> u32 {
    let channel = |shift: u32| {
        let a = f64::from((c >> shift) & 0xFF);
        let b = f64::from((to >> shift) & 0xFF);
        ((a + (b - a) * t).round() as u32) << shift
    };
    BLACK | channel(16) | channel(8) | channel(0)
}

/// `c` with its alpha, seen on an opaque ground.
fn over(c: u32, ground: u32) -> u32 {
    mix(ground, c, f64::from(c >> 24) / 255.0)
}

/// WCAG's contrast of two opaque colours, by their relative luminance.
pub(crate) fn contrast(a: u32, b: u32) -> f64 {
    let luminance = |c: u32| {
        let channel = |shift: u32| {
            let v = f64::from((c >> shift) & 0xFF) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `c` mixed towards `to`, 5% at a time, until `enough`; `to` at the end.
fn step(c: u32, to: u32, enough: impl Fn(u32) -> bool) -> u32 {
    (0..20)
        .map(|i| mix(c, to, f64::from(i) * 0.05))
        .find(|&m| enough(m))
        .unwrap_or(to)
}

/// `c` taken towards white on a dark ground, black on a light one, until it
/// has `floor` contrast on the ground.
fn lift(c: u32, floor: f64, ground: u32, dark: bool) -> u32 {
    let to = if dark { WHITE } else { BLACK };
    step(c, to, |m| contrast(m, ground) >= floor)
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    /// A real theme: its kind, then background, foreground, surface, border
    /// and accent. A high contrast theme's border is its contrastBorder.
    pub(crate) type Real = (&'static str, [&'static str; 5]);

    /// Default High Contrast.
    pub(crate) const HC: Real = (
        "hc-dark",
        ["#000000", "#FFFFFF", "#0C141F", "#6FC3DF", "#F38518"],
    );
    const HC_LIGHT: Real = (
        "hc-light",
        ["#FFFFFF", "#292929", "#FFFFFF", "#0F4A85", "#006BBD"],
    );
    const DARK_MODERN: Real = (
        "dark",
        ["#1F1F1F", "#CCCCCC", "#202020", "#313131", "#0078D4"],
    );
    pub(crate) const MONOKAI: Real = (
        "dark",
        ["#272822", "#f8f8f2", "#1e1f1c", "#414339", "#99947c"],
    );
    const ABYSS: Real = (
        "dark",
        ["#000c18", "#6688cc", "#262641", "#2b2b4a", "#596F99"],
    );
    pub(crate) const SOLARIZED_LIGHT: Real = (
        "light",
        ["#FDF6E3", "#657B83", "#EEE8D5", "#DDD6C1", "#b49471"],
    );
    const LIGHT_MODERN: Real = (
        "light",
        ["#FFFFFF", "#3B3B3B", "#F8F8F8", "#E5E5E5", "#005FB8"],
    );
    const REAL: [Real; 7] = [
        HC,
        HC_LIGHT,
        DARK_MODERN,
        MONOKAI,
        ABYSS,
        SOLARIZED_LIGHT,
        LIGHT_MODERN,
    ];

    /// The file the extension writes for it.
    fn file(&(kind, [background, foreground, surface, border, accent]): &Real) -> String {
        let mut v = json!({"v": 1, "kind": kind, "name": "a theme", "colors": {
            "background": background, "foreground": foreground, "surface": surface,
            "border": border, "accent": accent}});
        if kind.starts_with("hc") {
            v["colors"]["contrastBorder"] = border.into();
        }
        v.to_string()
    }

    fn made(text: &str) -> &'static VsTheme {
        Cache::default()
            .intern(text.to_string())
            .expect("a JSON object")
    }

    /// Its look, for the panel's pictures (panel.rs).
    pub(crate) fn look_of(t: &Real) -> &'static Look {
        made(&file(t)).look
    }

    #[test]
    fn the_four_hex_forms_are_read_alpha_last() {
        assert_eq!(parse("#abc"), Some(0xFFAABBCC));
        assert_eq!(parse("#abcd"), Some(0xDDAABBCC));
        assert_eq!(parse("#112233"), Some(0xFF112233));
        assert_eq!(parse("#11223344"), Some(0x44112233));
        for bad in ["112233", "#", "#12", "#12345", "#gg0000", "#+12", "red"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_file_with_no_usable_colours_draws_the_stock_look_of_its_kind() {
        for (text, light) in [
            (r#"{"v":1,"kind":"dark","name":"x"}"#, false),
            (r#"{"v":1,"kind":"hc-light"}"#, true),
            (r##"{"kind":"light","colors":{"background":"#fff"}}"##, true),
            (
                r##"{"kind":"dark","colors":{"background":"black","foreground":"#fff"}}"##,
                false,
            ),
            (r#"{"kind":"light","colors":"none"}"#, true),
        ] {
            let t = made(text);
            let want = look::look(if light { "light" } else { "dark" });
            assert!(std::ptr::eq(t.look, want), "{text}");
            assert!(std::ptr::eq(t.palette, Palette::of(!light)), "{text}");
        }
        // a BOM is passed over, and a bad optional colour alone is skipped
        let t = made(
            "\u{feff}{\"kind\":\"hc-dark\",\"colors\":{\"background\":\"#000\",\
             \"foreground\":\"#fff\",\"contrastBorder\":\"teal\"}}",
        );
        assert_eq!((t.look.name, t.look.double), ("vscode", false));
        assert_eq!(t.look.argb("window"), BLACK);
    }

    #[test]
    fn the_same_text_gives_the_same_pointers_and_a_changed_file_a_new_one() {
        let dir = crate::scratch::scratch("vstheme", "cache");
        let path = dir.join("vscode-theme.json");
        let _ = std::fs::remove_file(&path);
        let none = read(&dir);
        assert!(std::ptr::eq(none, &STOCK));
        assert!(std::ptr::eq(none.look, look::look("dark")));
        assert!(std::ptr::eq(none.palette, Palette::of(true)));

        std::fs::write(&path, file(&MONOKAI)).unwrap();
        let first = read(&dir);
        assert_eq!(first.look.name, "vscode");
        assert!(std::ptr::eq(read(&dir), first));

        // half written: the last answer stays
        std::fs::write(&path, "{\"v\":1,").unwrap();
        assert!(std::ptr::eq(read(&dir), first));

        std::fs::write(&path, file(&HC)).unwrap();
        let next = read(&dir);
        assert!(!std::ptr::eq(next.look, first.look));
        assert!(next.look.double);

        std::fs::write(&path, file(&MONOKAI)).unwrap();
        assert!(std::ptr::eq(read(&dir), first), "a theme seen is kept");

        std::fs::remove_file(&path).unwrap();
        assert!(std::ptr::eq(read(&dir), &STOCK));
    }

    #[test]
    fn every_floor_holds_on_the_real_themes() {
        for t in &REAL {
            let who = t.1[0];
            let made = made(&file(t));
            let l = made.look;
            let dark = !t.0.ends_with("light");
            let base = if dark { &look::DARK } else { &look::LIGHT };
            let bg = l.argb("window");
            // a real theme's surface is kept as it is
            assert_eq!(l.argb("panel"), at(parse(t.1[2]).unwrap(), 0xF7), "{who}");
            // the harder of the two grounds text is written on
            let panel = l.argb("panel") | BLACK;
            let on = |name: &str| contrast(l.argb(name), bg).min(contrast(l.argb(name), panel));
            for (name, floor) in [
                ("text", 5.5),
                ("dim", 4.5),
                ("faint", 3.5),
                ("idle", 3.5),
                ("recent", 3.5),
                ("accent", 4.5),
                ("project", 4.5),
                ("normal", 4.5),
                ("trim", 1.7),
            ] {
                assert!(on(name) >= floor, "{who} {name}: {}", on(name));
            }
            for name in [
                "waiting",
                "needs-input",
                "busy",
                "running",
                "queued",
                "cutoff",
                "warning",
                "critical",
                "warn",
                "error",
            ] {
                let stock = contrast(base.argb(name) | BLACK, base.argb("frame") | BLACK);
                let floor = stock.min(5.6);
                assert!(on(name) >= floor, "{who} {name}: {} {floor}", on(name));
            }
            let names = |l: &Look| l.colors.iter().map(|c| c.0).collect::<Vec<_>>();
            assert_eq!(names(l), names(&look::DARK), "{who}");

            let p = made.palette;
            let slots = |p: &Palette| p.colors.iter().map(|c| c.0).collect::<Vec<_>>();
            assert_eq!(slots(p), slots(&kit::DARK), "{who}");
            for (slot, hex) in p.colors {
                assert_eq!(
                    (hex.len(), u32::from_str_radix(&hex[1..], 16).is_ok()),
                    (9, true),
                    "{who} {slot}: {hex}"
                );
            }
            assert_eq!(p.dark(), dark, "{who}");
            assert_eq!(p.head_weight(), if dark { 400 } else { 600 }, "{who}");
            assert_eq!(p.color("window").as_argb_encoded(), bg, "{who}");
            assert_eq!(p.color("trim").alpha() == 0, !dark, "{who}");
        }
    }

    #[test]
    fn high_contrast_draws_with_its_outline_not_its_focus_colour() {
        for (t, double) in [(HC, true), (HC_LIGHT, false)] {
            let made = made(&file(&t));
            let outline = parse(t.1[3]).unwrap();
            for name in ["accent", "trim"] {
                assert_eq!(made.look.argb(name), outline, "{name}");
            }
            assert_eq!(made.look.argb("edge"), at(outline, 0x55));
            assert_eq!(made.look.argb("hover"), at(outline, 0x2E));
            assert_eq!(made.look.double, double);
            assert_eq!(
                made.palette.color("edge").as_argb_encoded(),
                at(outline, 0x70)
            );
        }
        for t in [DARK_MODERN, MONOKAI, ABYSS, SOLARIZED_LIGHT, LIGHT_MODERN] {
            assert!(!look_of(&t).double, "{}", t.1[0]);
        }
    }

    #[test]
    fn a_surface_far_from_the_ground_is_brought_near_and_text_reads_on_it() {
        for (kind, background, foreground, other) in [
            ("dark", "#1F1F1F", "#CCCCCC", "#FFFFFF"),
            ("light", "#FFFFFF", "#3B3B3B", "#000000"),
        ] {
            let text = json!({"kind": kind, "colors": {"background": background,
                "foreground": foreground, "surface": other, "input": other}})
            .to_string();
            let l = made(&text).look;
            let (bg, panel) = (l.argb("window"), l.argb("panel") | BLACK);
            assert!(contrast(panel, bg) <= 1.5, "{kind} {panel:08X}");
            for (name, floor) in [("text", 5.5), ("dim", 4.5), ("faint", 3.5)] {
                for ground in [bg, panel] {
                    let got = contrast(l.argb(name), ground);
                    assert!(got >= floor, "{kind} {name} {ground:08X}: {got}");
                }
            }
            assert!(contrast(l.argb("text"), l.argb("input")) >= 4.5, "{kind}");
        }
    }

    #[test]
    fn a_contrast_border_outside_high_contrast_or_a_clear_one_is_no_outline() {
        for (kind, outline) in [
            ("dark", "#00000000"),
            ("dark", "#FF00FF"),
            ("hc-dark", "#00000000"),
        ] {
            let text = json!({"kind": kind, "colors": {"background": "#000000",
                "foreground": "#FFFFFF", "contrastBorder": outline, "accent": "#F38518"}})
            .to_string();
            let l = made(&text).look;
            assert_eq!(l.argb("accent"), 0xFFF38518, "{kind} {outline}");
            assert!(!l.double, "{kind} {outline}");
        }
    }

    #[test]
    fn the_state_colours_stay_apart() {
        let states = ["waiting", "busy", "running", "queued", "cutoff", "idle"];
        for t in &REAL {
            let l = look_of(t);
            for (i, a) in states.iter().enumerate() {
                for b in &states[i + 1..] {
                    let (x, y) = (l.argb(a), l.argb(b));
                    let apart: u32 = [16, 8, 0]
                        .iter()
                        .map(|&s| ((x >> s) & 0xFF).abs_diff((y >> s) & 0xFF))
                        .sum();
                    assert!(apart >= 40, "{} {a} {x:08X} {b} {y:08X}", t.1[0]);
                }
            }
        }
    }
}
