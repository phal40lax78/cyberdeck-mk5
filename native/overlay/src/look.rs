// The overlay's two looks, as the WPF overlay had them
// ($script:ChatOverlayPalettes, frozen in tests/vectors/oracle/panel.ps1
// since the WPF overlay's removal): each colour by its
// name, the two washes a tile takes of its state's colour and the tray dot's
// ring. A name gives its
// colour as Get-ChatOverlayBrush does: a name in the palette (any case, as a
// PowerShell hashtable reads it), or #RRGGBB / #AARRGGBB itself, and any
// other name the text colour.

pub struct Look {
    pub name: &'static str,
    pub(crate) colors: &'static [(&'static str, u32)],
    /// how much of its state's colour a tile takes for a chat that needs
    /// you, and for one at work (Get-ChatOverlayTileWash)
    pub wash_need: f64,
    pub wash_work: f64,
    /// the tray dot's ring, #RRGGBB (Set-ChatOverlayTrayColor)
    pub tray_ring: u32,
    /// the frame's second line, inside its own (panel::frame)
    pub double: bool,
}

// The floors the dark colours were picked to (WCAG contrast on the window and
// panel grounds): dim 6.5:1 or more, faint and recent 3.5:1, the cut-off red
// 5.6:1 (5:1 in the light look). Copies to change with it: CO.colors in
// src/overlay-mac.ps1 (held by tests/overlay-mac-check.js), the setup
// window's dark palette, the state colours in tray.rs and gate.rs, and the
// default skin's `colours` (skins/default/skin.json).
pub(crate) static DARK: Look = Look {
    name: "dark",
    colors: &[
        ("waiting", 0xFFF0B537),
        ("needs-input", 0xFFF0B537),
        ("busy", 0xFF1DED83),
        ("running", 0xFF4EA1FF),
        ("idle", 0xFF6E7283),
        ("queued", 0xFFB48CFF),
        ("cutoff", 0xFFF75049),
        ("recent", 0xFF6E697C),
        ("text", 0xFFE2DCCF),
        ("dim", 0xFF9A95A3),
        ("faint", 0xFF6E697C),
        ("project", 0xFF5EF6FF),
        ("frame", 0xF20E0E17),
        ("edge", 0x555EF6FF),
        ("track", 0x2EE2DCCF),
        ("normal", 0xFF5EF6FF),
        ("warning", 0xFFF0B537),
        ("critical", 0xFFF75049),
        ("warn", 0xFFF0B537),
        ("error", 0xFFF75049),
        ("panel", 0xF7120F19),
        ("hover", 0x2E5EF6FF),
        ("accent", 0xFF5EF6FF),
        ("onAccent", 0xFF0E0E17),
        ("window", 0xFF08080D),
        ("input", 0xFF050508),
        ("inputEdge", 0x705EF6FF),
        ("select", 0x245EF6FF),
        ("ghost", 0x17E2DCCF),
        ("trim", 0xFF5EF6FF),
    ],
    wash_need: 0.22,
    wash_work: 0.10,
    tray_ring: 0x5EF6FF,
    double: true,
};

pub(crate) static LIGHT: Look = Look {
    name: "light",
    colors: &[
        ("waiting", 0xFFC98A00),
        ("needs-input", 0xFFC98A00),
        ("busy", 0xFF1A8F4C),
        ("running", 0xFF1F6FEB),
        ("idle", 0xFF8C959F),
        ("queued", 0xFF8250DF),
        ("cutoff", 0xFFCF222E),
        ("recent", 0xFF8C959F),
        ("text", 0xFF1F2328),
        ("dim", 0xFF57606A),
        ("faint", 0xFF8C959F),
        ("project", 0xFF0969DA),
        ("frame", 0xF2FAFAFB),
        ("edge", 0x26000000),
        ("track", 0x1F000000),
        ("normal", 0xFF0969DA),
        ("warning", 0xFFBF8700),
        ("critical", 0xFFCF222E),
        ("warn", 0xFF9A6700),
        ("error", 0xFFCF222E),
        ("panel", 0xFAFFFFFF),
        ("hover", 0x1A000000),
        ("accent", 0xFF0969DA),
        ("onAccent", 0xFFFFFFFF),
        ("window", 0xFFF6F8FA),
        ("input", 0xFFFFFFFF),
        ("inputEdge", 0x40000000),
        ("select", 0x290969DA),
        ("ghost", 0x0E000000),
        ("trim", 0x26000000),
    ],
    wash_need: 0.15,
    wash_work: 0.08,
    tray_ring: 0x130A1E,
    double: false,
};

/// The Character view's hover card (card::face_hud) and menu (menu::build):
/// their tokens in the HUD's colours, the same on either theme as the HUD is. It has no WPF
/// twin either; a test ties each token to the HUD list below.
const HUD_CARD: Look = Look {
    name: "hud",
    colors: &[
        ("waiting", 0xFFF0B537),
        ("needs-input", 0xFFF0B537),
        ("busy", 0xFF5EF6FF),
        ("running", 0xFF5EF6FF),
        ("idle", 0xFF8A5C61),
        ("queued", 0xFF4CB4BD),
        ("cutoff", 0xFFF75049),
        ("recent", 0xFF8A5C61),
        ("text", 0xFF5EF6FF),
        ("dim", 0xFF4CB4BD),
        ("faint", 0xFF8A5C61),
        ("project", 0xFF5EF6FF),
        ("frame", 0xF20E0E17),
        ("edge", 0xFF682525),
        ("track", 0xFF3A1A20),
        ("normal", 0xFF5EF6FF),
        ("warning", 0xFFF0B537),
        ("critical", 0xFFF75049),
        ("warn", 0xFFF0B537),
        ("error", 0xFFF75049),
        ("trim", 0xFFF75049),
        ("ram", 0xFF78D0BE),
        ("health", 0xFFF04E5E),
        ("health-max", 0xFF6B6054),
        ("exp", 0xFF96EBDF),
        ("stamina", 0xFFC9A030),
        ("drop", 0xFFA8F2EC),
        ("drop-edge", 0xFFF4FFFF),
        ("rush", 0xFFFFD645),
        ("rush-lost", 0xFFFD6F13),
        // the menu's ground, its lit row and its marks: the game's map
        // popup and the picked entry of its lists
        ("panel", 0xF70E0E17),
        ("hover", 0xFF7A2528),
        ("accent", 0xFF5EF6FF),
    ],
    wash_need: 0.22,
    wash_work: 0.10,
    tray_ring: 0x5EF6FF,
    double: false,
};

/// The HUD's own colours (Character view, hud.rs), read by
/// [Look::hud]: one list for both themes, as the HUD carries its own
/// grounds and halos and so reads on any wallpaper. It has no WPF twin on
/// purpose - the WPF overlay draws no HUD - so a test that holds DARK and
/// LIGHT to $script:ChatOverlayPalettes (the test
/// dark_is_the_wpf_dark_palette) skips it.
const HUD: &[(&str, u32)] = &[
    // the lit marks: interactive labels, the key badge, the secondary
    // plate, the box's edge in its plain tone
    ("hudText", 0xFF5EF6FF),
    ("hudTextDim", 0xFF4CB4BD),
    // the spoken words: the game's dialogue cyan
    ("hudInk", 0xFF5EF6FF),
    // the speaker's `Name:`, the game's coral
    ("hudName", 0xFFFF7067),
    // red text: tags, hints, micro labels
    ("hudChrome", 0xFFF75049),
    // red lines: outlines, rules, the box's edge in the red tone
    ("hudLine", 0xFFF75049),
    ("hudLineDim", 0xFF682525),
    // the primary plate, a waiting chat
    ("hudPrimary", 0xFFF0B537),
    // text and glyphs on a filled plate or badge
    ("hudOnPlate", 0xFF120F19),
    // a chat at work, finished unread, the live share and the pips lit
    ("hudWork", 0xFF5EF6FF),
    ("hudCut", 0xFFF75049),
    // an idle chat, a desaturated red at rest
    ("hudIdle", 0xFF8A5C61),
    // the speech box's soft plate, black at 40 %: the game's 27 %
    // turned up for readability over any wallpaper
    ("hudPlate", 0x66000000),
    ("hudTagFill", 0xD90E0E17),
    // the reply picker (the measured dialogue spec): the primary plate,
    // text on it and on the other plate, the selected plate's thin dark
    // edge and the primary one's red bloom
    ("hudSayPrimary", 0xFFFFD740),
    ("hudSayOnPrimary", 0xFF200000),
    ("hudSayOnOptional", 0xFF000000),
    ("hudSayEdge", 0xE62A0404),
    ("hudSayBloom", 0x99FF3A1C),
    // the speaker's tag: outline and caps, its fill top to bottom
    ("hudTag", 0xFFFF5A4F),
    ("hudTagTop", 0xEB150B11),
    ("hudTagBottom", 0xEB2E0C14),
    // the speech box's texts' 1-unit drop shadow
    ("hudSayShadow", 0x99000000),
    // every mark's own dark halo, in place of a plate behind the stage
    ("hudHalo", 0xDB08080D),
    // a gauge's unlit track, a dark red channel that reads on the halo
    ("hudTrack", 0xFF3A1A20),
    // the gauge card's RAM pips and level badge: the game's teal under its
    // health bar (design/cp-ui/ref/damage/dmgHP.jpg)
    ("hudRam", 0xFF78D0BE),
    // its 5h window is the health bar over that row: the red, and the grey
    // line above it (design/cp-ui/ref/hud/s0_tl.png), unlit
    ("hudHealth", 0xFFF04E5E),
    ("hudHealthMax", 0xFF6B6054),
    // that grey line lit, the game's EXP line: the reset timer's share gone,
    // its pale cyan (design/cp-ui/ref/hud/exp_bar.png, ~#93E5DC; the lv19
    // level-up clip reads ~#9AF1E2)
    ("hudExp", 0xFF96EBDF),
    // a model's week is the stamina line under the RAM, the game's gold
    ("hudStamina", 0xFFC9A030),
    // a bar's drop (bars.rs): the lost share's pale block and its sliver
    ("hudDrop", 0xFFA8F2EC),
    ("hudDropEdge", 0xFFF4FFFF),
    // over the health bar while its 5h will not last to the reset: the
    // game's adrenaline, and the block of it just lost, both as a clip of
    // the perk reads (youtu.be/qQo76Fheexo, 0:31 to 0:43)
    ("hudRush", 0xFFFFD645),
    ("hudRushLost", 0xFFFD6F13),
    // the reply timer, the canon's timed dialog bar as measured
    // (design/cp-ui hud-spec 3.7, Dialog-timed.mp4): its fill, its outline
    // and the dim ring between them
    ("hudTimer", 0xFFF0505E),
    ("hudTimerEdge", 0xFFD24E54),
    ("hudTimerRing", 0xFFA51E23),
    // the ask card as the game's confirm dialog (card.rs Dialog, measured
    // off File Save.png): the frame's red edge and dark fill, its dim
    // strip, its words; the answers' dull cyan edge and their key discs
    ("hudDialogEdge", 0xFFFE4622),
    ("hudDialogFill", 0xF0250D17),
    ("hudDialogStrip", 0xFF7F2A27),
    ("hudDialogText", 0xFFFF635A),
    ("hudKeyEdge", 0xFF318488),
    ("hudKey", 0xFF55DEE7),
    // a status box's dim edge and unlit icon (hud.rs status_box)
    ("hudBoxTrack", 0xFF3A2C10),
    ("hudFlash", 0xFFF75049),
];

/// The look a theme names: light, or dark for anything else - the panel
/// resolves 'system' before it asks (app.rs, through win32::system_dark;
/// Resolve-ChatOverlayTheme).
pub fn look(theme: &str) -> &'static Look {
    if theme.eq_ignore_ascii_case("light") {
        &LIGHT
    } else {
        &DARK
    }
}

/// The hover card's and the menu's look in Character view, whatever the theme.
pub fn hud_card() -> &'static Look {
    &HUD_CARD
}

/// #RRGGBB or #AARRGGBB as 0xAARRGGBB; None for anything else.
fn hex(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(0xFF00_0000 | v),
        8 => Some(v),
        _ => None,
    }
}

impl Look {
    /// The colour a name gives, as 0xAARRGGBB.
    pub fn argb(&self, name: &str) -> u32 {
        if name.starts_with('#')
            && let Some(v) = hex(name)
        {
            return v;
        }
        self.colors
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .or_else(|| self.colors.iter().find(|(n, _)| *n == "text"))
            .map_or(0xFF00_0000, |&(_, v)| v)
    }

    /// A HUD colour by its name (the HUD list above, the same in both
    /// looks), as `argb` reads its own: any case, #hex itself; a name the
    /// HUD list lacks is the look's own.
    pub fn hud(&self, name: &str) -> u32 {
        if name.starts_with('#')
            && let Some(v) = hex(name)
        {
            return v;
        }
        HUD.iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map_or_else(|| self.argb(name), |&(_, v)| v)
    }

    /// A tile's ground: its state's colour at the wash for a chat that
    /// needs you or one at work, none for the rest
    /// (Get-ChatOverlayTileWash): alpha [Math]::Round(255 * wash), which
    /// rounds half to even.
    pub fn tile_wash(&self, status: &str) -> u32 {
        let a = match status.to_ascii_lowercase().as_str() {
            "waiting" | "needs-input" | "cutoff" => self.wash_need,
            "busy" | "running" => self.wash_work,
            _ => 0.0,
        };
        self.washed(status, a)
    }

    fn washed(&self, name: &str, a: f64) -> u32 {
        let alpha = (255.0 * a).round_ties_even() as u32;
        (alpha << 24) | (self.argb(name) & 0x00FF_FFFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_hex_and_the_text_fallback() {
        let d = look("dark");
        assert_eq!(d.argb("waiting"), 0xFFF0B537);
        assert_eq!(d.argb("Waiting"), 0xFFF0B537, "a hashtable reads any case");
        assert_eq!(d.argb("frame"), 0xF20E0E17);
        assert_eq!(d.argb("#01000000"), 0x01000000);
        assert_eq!(d.argb("#123456"), 0xFF123456);
        assert_eq!(d.argb("no-such"), d.argb("text"));
        assert_eq!(look("LIGHT").name, "light");
        assert_eq!(look("system").name, "dark");
    }

    /// The HUD's list: the same in both looks, any case, #hex passed
    /// through, a name it lacks the look's own.
    #[test]
    fn the_hud_tokens_and_their_hex_pass_through() {
        let (d, l) = (look("dark"), look("light"));
        assert_eq!(d.hud("hudText"), 0xFF5EF6FF);
        assert_eq!(d.hud("HUDTIMER"), 0xFFF0505E);
        assert_eq!(l.hud("hudPlate"), d.hud("hudPlate"));
        assert_eq!(d.hud("hudTimerEdge"), 0xFFD24E54);
        assert_eq!(l.hud("hudInk"), 0xFF5EF6FF);
        assert_eq!(l.hud("hudSayPrimary"), d.hud("hudSayPrimary"));
        assert_eq!(d.hud("#80112233"), 0x80112233);
        assert_eq!(d.hud("#112233"), 0xFF112233);
        assert_eq!(d.hud("waiting"), d.argb("waiting"));
        assert_eq!(l.hud("no-such"), l.argb("text"));
        // the 30 mirrored tokens stay where they were
        assert_eq!(d.colors.len(), 30);
        assert_eq!(l.colors.len(), 30);
    }

    /// DARK is kept by hand beside $script:ChatOverlayPalettes.dark (frozen in
    /// tests/vectors/oracle/panel.ps1): read the ps1's block and hold every Rust key, the two washes and the tray ring
    /// to it. Not compared: `unlocked` (a row clock's unlit segments) and
    /// `serif` (a font list, WPF's alone): Look carries neither.
    #[test]
    fn dark_is_the_wpf_dark_palette() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/vectors/oracle/panel.ps1"
        );
        let ps1 = std::fs::read_to_string(path).expect("oracle/panel.ps1 is readable");
        let at = ps1
            .find("$script:ChatOverlayPalettes")
            .expect("the palettes table is in the ps1");
        let rest = &ps1[at..];
        let open = rest.find("dark").expect("the dark block is in the ps1");
        let rest = &rest[open..];
        let start = rest.find("@{").expect("the dark block opens") + 2;
        let end = start
            + rest[start..]
                .find("\n    }")
                .expect("the dark block closes");
        let mut ps: std::collections::HashMap<String, String> = Default::default();
        for line in rest[start..end].lines() {
            for part in line.split(';') {
                if let Some((k, v)) = part.split_once('=') {
                    let unq = |s: &str| s.trim().trim_matches('\'').to_string();
                    ps.insert(unq(k), unq(v));
                }
            }
        }
        assert!(ps.len() > 20, "the dark block parsed to {} keys", ps.len());
        // '#RRGGBB' is opaque, '#AARRGGBB' as it is
        let argb = |hex: &str| -> u32 {
            let h = hex.strip_prefix('#').expect("a #hex colour");
            let v = u32::from_str_radix(h, 16).expect("hex digits");
            if h.len() == 6 { 0xFF00_0000 | v } else { v }
        };
        for (key, want) in DARK.colors {
            let got = ps
                .get(*key)
                .unwrap_or_else(|| panic!("{key} is not in the ps1"));
            assert_eq!(argb(got), *want, "{key}: ps1 {got}");
        }
        for (key, want) in [("washNeed", DARK.wash_need), ("washWork", DARK.wash_work)] {
            let got: f64 = ps[key].parse().expect("a number");
            assert_eq!(got, want, "{key}");
        }
        assert_eq!(
            argb(&ps["trayRing"]) & 0x00FF_FFFF,
            DARK.tray_ring,
            "trayRing"
        );
    }

    /// The card's tokens are the HUD list's, not a second copy of its hex.
    #[test]
    fn hud_card_keeps_the_huds_colours() {
        let (h, d) = (hud_card(), look("dark"));
        for (card, hud) in [
            ("trim", "hudLine"),
            ("edge", "hudLineDim"),
            ("text", "hudText"),
            ("normal", "hudText"),
            ("project", "hudText"),
            ("dim", "hudTextDim"),
            ("queued", "hudTextDim"),
            ("faint", "hudIdle"),
            ("idle", "hudIdle"),
            ("recent", "hudIdle"),
            ("waiting", "hudPrimary"),
            ("needs-input", "hudPrimary"),
            ("warning", "hudPrimary"),
            ("warn", "hudPrimary"),
            ("busy", "hudWork"),
            ("running", "hudWork"),
            ("cutoff", "hudCut"),
            ("critical", "hudCut"),
            ("error", "hudCut"),
            ("track", "hudTrack"),
            ("ram", "hudRam"),
            ("health", "hudHealth"),
            ("health-max", "hudHealthMax"),
            ("exp", "hudExp"),
            ("stamina", "hudStamina"),
            ("drop", "hudDrop"),
            ("drop-edge", "hudDropEdge"),
            ("rush", "hudRush"),
            ("rush-lost", "hudRushLost"),
            ("accent", "hudText"),
        ] {
            assert_eq!(h.argb(card), d.hud(hud), "{card}");
        }
        // the frame is the dark look's own
        assert_eq!(h.argb("frame"), d.argb("frame"));
        // the menu's own, never the fallback, which is the text's cyan
        for name in ["panel", "hover"] {
            assert_ne!(h.argb(name), h.argb("text"), "{name}");
        }
        assert_eq!(h.name, "hud");
    }

    /// 255 * 0.10 is 25.5 to the double, which [Math]::Round takes to 26.
    #[test]
    fn washes_round_half_to_even() {
        let d = look("dark");
        assert_eq!(d.tile_wash("busy") >> 24, 26);
        assert_eq!(d.tile_wash("waiting") >> 24, 56);
        assert_eq!(d.tile_wash("idle") >> 24, 0);
        let l = look("light");
        assert_eq!(l.tile_wash("cutoff"), (38 << 24) | 0xCF222E);
        assert_eq!(l.tile_wash("running") >> 24, 20);
    }
}
