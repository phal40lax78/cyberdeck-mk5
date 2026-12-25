// The kit the phone, Maintenance and settings windows and the console share
// (docs/settings-window-spec.md 5.1): `pal.slint` (the one `Pal` global),
// `widgets.slint` (Button, Field, Tick, the sidebar, the page rows ...),
// `tipped.slint` and `dropdown.slint` (moved from the console), and here the
// two palettes that paint `Pal`. `drive` (the drive files' machinery) and
// `testkit` (the vector files' runner) are what the windows' tests stand on.
//
// Each window's `slint!` makes its own `Pal` type from pal.slint, so painting
// is a macro, [paint_pal], which the windows of the two palettes call with their
// own `Pal` in scope; the console paints its own from look.rs.
//
// `shell` (the backend, the shell's thread-local, the lock claim) is Windows
// only, as its windows are; `sys` (the system calls the window processes share)
// has a Mac twin for the console, mac/kit_sys.rs.

pub mod drive;
#[cfg(windows)]
pub mod shell;
#[cfg_attr(not(windows), path = "../mac/kit_sys.rs")]
pub mod sys;
#[cfg(test)]
pub mod testkit;

use slint::Color;

/// One look's values: `#AARRGGBB` colours, the heading's face and weight
/// and whether its rule shows.
pub struct Palette {
    pub name: &'static str,
    pub colors: &'static [(&'static str, &'static str)],
    pub head_font: &'static str,
    pub head_weight: &'static str,
    pub rule: &'static str,
}

pub static DARK: Palette = Palette {
    name: "dark",
    colors: &[
        ("window", "#FF08080D"),
        ("panel", "#F7120F19"),
        ("text", "#FFE2DCCF"),
        ("dim", "#FF9A95A3"),
        ("faint", "#FF6E697C"),
        ("input", "#FF050508"),
        ("inputEdge", "#705EF6FF"),
        ("edge", "#705EF6FF"),
        ("line", "#4D5EF6FF"),
        ("hover", "#2E5EF6FF"),
        ("accent", "#FF5EF6FF"),
        ("onAccent", "#FF0E0E17"),
        ("fill", "#FF3FD3DC"),
        ("onFill", "#FF0E0E17"),
        ("select", "#3D5EF6FF"),
        ("ok", "#FF1DED83"),
        ("warn", "#FFF0B537"),
        ("error", "#FFF75049"),
        ("link", "#FF5EF6FF"),
        ("bar", "#2EF0B537"),
        ("trim", "#FF5EF6FF"),
    ],
    head_font: "Bahnschrift, Segoe UI, Malgun Gothic, Microsoft YaHei UI",
    head_weight: "Normal",
    rule: "Visible",
};

pub static LIGHT: Palette = Palette {
    name: "light",
    colors: &[
        ("window", "#FFF6F8FA"),
        ("panel", "#FAFFFFFF"),
        ("text", "#FF1F2328"),
        ("dim", "#FF57606A"),
        ("faint", "#FF8C959F"),
        ("input", "#FFFFFFFF"),
        ("inputEdge", "#40000000"),
        ("edge", "#40000000"),
        ("line", "#1F000000"),
        ("hover", "#12000000"),
        ("accent", "#FF0969DA"),
        ("onAccent", "#FFFFFFFF"),
        ("fill", "#FF0969DA"),
        ("onFill", "#FFFFFFFF"),
        ("select", "#290969DA"),
        ("ok", "#FF1A7F37"),
        ("warn", "#FF9A6700"),
        ("error", "#FFCF222E"),
        ("link", "#FF0969DA"),
        ("bar", "#26D4A72C"),
        ("trim", "#00000000"),
    ],
    head_font: "Segoe UI",
    head_weight: "Normal",
    rule: "Collapsed",
};

// the light look's heading is SemiBold; the table is the PowerShell's, so the
// weight is said apart
const LIGHT_HEAD_WEIGHT: &str = "SemiBold";

impl Palette {
    pub fn of(dark: bool) -> &'static Palette {
        if dark { &DARK } else { &LIGHT }
    }

    /// The heading's weight as Slint takes it: 600 for SemiBold, else 400.
    pub fn head_weight(&self) -> i32 {
        let word = if self.name == "light" {
            LIGHT_HEAD_WEIGHT
        } else {
            self.head_weight
        };
        if word == "SemiBold" { 600 } else { 400 }
    }

    /// The heading's face: the first of the list.
    pub fn head_face(&self) -> &'static str {
        self.head_font
            .split(',')
            .next()
            .unwrap_or("Segoe UI")
            .trim()
    }

    /// Whether the heading's rule shows (the dark look's).
    pub fn dark(&self) -> bool {
        self.rule == "Visible"
    }

    /// A slot's colour by its name; one the table lacks is magenta, as a
    /// missed brush would show.
    pub fn color(&self, name: &str) -> Color {
        let hex = self
            .colors
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, h)| *h)
            .unwrap_or("#FFFF00FF");
        argb(hex)
    }
}

/// `#AARRGGBB` as Slint's colour; a malformed value is magenta, as a missed
/// brush would show.
pub fn argb(hex: &str) -> Color {
    let v = hex
        .strip_prefix('#')
        .filter(|h| h.len() == 8)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0xFFFF_00FF);
    Color::from_argb_u8((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Paints the `Pal` global of `$ui` (a window whose `slint!` re-exports the
/// kit's `Pal`, which must be in scope at the call) from a [Palette]: every
/// slot of pal.slint, the heading's face and weight and the dark rule.
// only the settings window calls it, which a Mac does not have
#[cfg_attr(not(windows), allow(unused_macros))]
macro_rules! paint_pal {
    ($ui:expr, $palette:expr) => {{
        use ::slint::ComponentHandle as _;
        let pal: &$crate::kit::Palette = $palette;
        let p = $ui.global::<Pal>();
        p.set_dark(pal.dark());
        p.set_window(pal.color("window"));
        p.set_panel(pal.color("panel"));
        p.set_text(pal.color("text"));
        p.set_dim(pal.color("dim"));
        p.set_faint(pal.color("faint"));
        p.set_input(pal.color("input"));
        p.set_input_edge(pal.color("inputEdge"));
        p.set_edge(pal.color("edge"));
        p.set_line(pal.color("line"));
        p.set_hover(pal.color("hover"));
        p.set_accent(pal.color("accent"));
        p.set_on_accent(pal.color("onAccent"));
        p.set_fill(pal.color("fill"));
        p.set_on_fill(pal.color("onFill"));
        p.set_select(pal.color("select"));
        p.set_ok(pal.color("ok"));
        p.set_warn(pal.color("warn"));
        p.set_error(pal.color("error"));
        p.set_link(pal.color("link"));
        p.set_bar(pal.color("bar"));
        p.set_trim(pal.color("trim"));
        p.set_head_font(pal.head_face().into());
        p.set_head_weight(pal.head_weight());
    }};
}
#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use paint_pal;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::scene;

    #[test]
    fn a_hex_colour_is_alpha_first_and_a_bad_one_is_magenta() {
        let c = argb("#705EF6FF");
        assert_eq!(
            (c.alpha(), c.red(), c.green(), c.blue()),
            (0x70, 0x5E, 0xF6, 0xFF)
        );
        let bad = argb("5EF6FF");
        assert_eq!(
            (bad.alpha(), bad.red(), bad.green(), bad.blue()),
            (255, 255, 0, 255)
        );
    }

    /// The colour slots a window's `Pal` has, as the table names them: one
    /// list for `paint_pal!`'s own and the test's. A slot the table has and
    /// this list lacks (or the other way) fails the first test below.
    const SLOTS: [&str; 21] = [
        "window",
        "panel",
        "text",
        "dim",
        "faint",
        "input",
        "inputEdge",
        "edge",
        "line",
        "hover",
        "accent",
        "onAccent",
        "fill",
        "onFill",
        "select",
        "ok",
        "warn",
        "error",
        "link",
        "bar",
        "trim",
    ];

    /// The values the phone window's two palettes had before the kit took
    /// them over (phone::view `DARK` and `LIGHT`, #AARRGGBB): the kit's tables
    /// give each of them back, so the phone's pixels did not move.
    const PHONE_WAS: [(&str, &str, &str); 18] = [
        ("window", "#FF08080D", "#FFF6F8FA"),
        ("text", "#FFE2DCCF", "#FF1F2328"),
        ("dim", "#FF9A95A3", "#FF57606A"),
        ("faint", "#FF6E697C", "#FF8C959F"),
        ("input", "#FF050508", "#FFFFFFFF"),
        ("edge", "#705EF6FF", "#40000000"),
        ("line", "#4D5EF6FF", "#1F000000"),
        ("hover", "#2E5EF6FF", "#12000000"),
        ("accent", "#FF5EF6FF", "#FF0969DA"),
        ("fill", "#FF3FD3DC", "#FF0969DA"),
        ("onFill", "#FF0E0E17", "#FFFFFFFF"),
        ("select", "#3D5EF6FF", "#290969DA"),
        ("ok", "#FF1DED83", "#FF1A7F37"),
        ("warn", "#FFF0B537", "#FF9A6700"),
        ("error", "#FFF75049", "#FFCF222E"),
        ("link", "#FF5EF6FF", "#FF0969DA"),
        ("bar", "#2EF0B537", "#26D4A72C"),
        ("trim", "#FF5EF6FF", "#00000000"),
    ];

    #[test]
    fn the_tables_hold_the_slots_of_pal_and_the_phones_old_values() {
        for pal in [&DARK, &LIGHT] {
            let mut names: Vec<_> = pal.colors.iter().map(|(n, _)| *n).collect();
            names.sort_unstable();
            let mut slots = SLOTS.to_vec();
            slots.sort_unstable();
            assert_eq!(names, slots, "{}: the table and the slot list", pal.name);
        }
        for (slot, dark, light) in PHONE_WAS {
            assert_eq!(DARK.color(slot), argb(dark), "dark {slot}");
            assert_eq!(LIGHT.color(slot), argb(light), "light {slot}");
        }
        assert_eq!((DARK.head_face(), DARK.head_weight()), ("Bahnschrift", 400));
        assert_eq!((LIGHT.head_face(), LIGHT.head_weight()), ("Segoe UI", 600));
        assert!(DARK.dark() && !LIGHT.dark());
    }

    /// The slots the phone window did not have take the console's and
    /// Maintenance's look (look.rs): the kit does not repaint a window that
    /// reads them.
    #[test]
    fn the_slots_the_phone_lacked_are_the_looks_own() {
        for pal in [&DARK, &LIGHT] {
            let look = crate::look::look(pal.name);
            for (slot, key) in [
                ("panel", "panel"),
                ("inputEdge", "inputEdge"),
                ("onAccent", "onAccent"),
            ] {
                let v = look.argb(key);
                let want =
                    Color::from_argb_u8((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8);
                assert_eq!(pal.color(slot), want, "{} {slot}", pal.name);
            }
        }
    }

    /// Every slot of a window's `Pal`, read back after `paint_pal!`, is the
    /// palette's colour: a slot the macro misses stays at Slint's default and
    /// fails here. Both windows, both looks.
    #[cfg(windows)]
    macro_rules! slots_of {
        ($pal:expr, $want:expr, $who:expr) => {{
            let (p, w) = (&$pal, $want);
            assert_eq!(p.get_dark(), w.dark(), "{} {} dark", $who, w.name);
            assert_eq!(
                p.get_window(),
                w.color("window"),
                "{} {} window",
                $who,
                w.name
            );
            assert_eq!(p.get_panel(), w.color("panel"), "{} {} panel", $who, w.name);
            assert_eq!(p.get_text(), w.color("text"), "{} {} text", $who, w.name);
            assert_eq!(p.get_dim(), w.color("dim"), "{} {} dim", $who, w.name);
            assert_eq!(p.get_faint(), w.color("faint"), "{} {} faint", $who, w.name);
            assert_eq!(p.get_input(), w.color("input"), "{} {} input", $who, w.name);
            assert_eq!(
                p.get_input_edge(),
                w.color("inputEdge"),
                "{} {} input-edge",
                $who,
                w.name
            );
            assert_eq!(p.get_edge(), w.color("edge"), "{} {} edge", $who, w.name);
            assert_eq!(p.get_line(), w.color("line"), "{} {} line", $who, w.name);
            assert_eq!(p.get_hover(), w.color("hover"), "{} {} hover", $who, w.name);
            assert_eq!(
                p.get_accent(),
                w.color("accent"),
                "{} {} accent",
                $who,
                w.name
            );
            assert_eq!(
                p.get_on_accent(),
                w.color("onAccent"),
                "{} {} on-accent",
                $who,
                w.name
            );
            assert_eq!(p.get_fill(), w.color("fill"), "{} {} fill", $who, w.name);
            assert_eq!(
                p.get_on_fill(),
                w.color("onFill"),
                "{} {} on-fill",
                $who,
                w.name
            );
            assert_eq!(
                p.get_select(),
                w.color("select"),
                "{} {} select",
                $who,
                w.name
            );
            assert_eq!(p.get_ok(), w.color("ok"), "{} {} ok", $who, w.name);
            assert_eq!(p.get_warn(), w.color("warn"), "{} {} warn", $who, w.name);
            assert_eq!(p.get_error(), w.color("error"), "{} {} error", $who, w.name);
            assert_eq!(p.get_link(), w.color("link"), "{} {} link", $who, w.name);
            assert_eq!(p.get_bar(), w.color("bar"), "{} {} bar", $who, w.name);
            assert_eq!(p.get_trim(), w.color("trim"), "{} {} trim", $who, w.name);
            assert_eq!(
                p.get_head_font().as_str(),
                w.head_face(),
                "{} {} head-font",
                $who,
                w.name
            );
            assert_eq!(
                p.get_head_weight(),
                w.head_weight(),
                "{} {} head-weight",
                $who,
                w.name
            );
        }};
    }

    #[cfg(windows)]
    #[test]
    fn every_slot_of_a_windows_pal_is_painted_from_the_palette() {
        use slint::ComponentHandle;
        for dark in [true, false] {
            let want = Palette::of(dark);
            let (ui, _win) =
                scene::golden::component(|| crate::settings::view::SettingsWindow::new().unwrap());
            crate::settings::view::paint(&ui, dark);
            slots_of!(ui.global::<crate::settings::view::Pal>(), want, "settings");
        }
    }
}
