// The panel's notes, as a strip of lines above it in a window of their
// own: Panel view's header notes (memory, a leak, an error, the usage
// ask), each reload asked, and what a chip's open or delete said - each a
// glyph in its tone's colour and the first line of its words, no box, no
// wash, no ground. They were markers in the panel's own stack, which grew
// and shrank the panel as they came and went and left the right of a
// short marker blank (Add-ChatOverlayNotice); here the panel does not know
// them, and a line has the panel's whole width to be said in, elided
// where it runs out. The words of a line, whole, are the card's, and its
// tooltip is the ask's chats or the reload's why (model::head_notices,
// model::reloads, model::said_notice).
//
// Out: the prims, the size, the items the chip and the card go by (the
// panel's own Item, in this window's units), and the region the window
// takes the pointer on - the lines alone, the strip's gaps and its width
// beside a short line let the pointer through to what is under it. Pure
// but for the measure, which asks Slint how wide a text is. Where it
// stands is model::notes_placement's.

use serde_json::Value;

use crate::art::{self, Xf};
use crate::brief;
use crate::clock::{self, Wall};
use crate::hud;
use crate::look::Look;
use crate::model::{self, eq, s};
use crate::panel::{self, Item, Said};
use crate::scene::{self, Draw, Font, Measure, Prim};

/// A line's height and what lies between two lines, units.
pub const LINE_H: f64 = 16.0;
const LINE_GAP: f64 = 2.0;
/// The 12 x 12 glyph (art::notice_glyph) and the space after it.
const GLYPH: f64 = 12.0;
const GLYPH_GAP: f64 = 6.0;
const TEXT: Font = Font::new(11.0);
/// The strip's gap to the panel's top edge, units.
pub const GAP: f64 = 4.0;
/// The shade ring's strength (hud::RING): with no ground, a light ink alone
/// was lost on a light window or a busy wallpaper and a dark one on a dark
/// window, so every glyph and text has a rim of the other end of the scale.
const SHADE: f64 = 0.8;

/// The rim's colour for `ink`: near-black under a light ink, white under a
/// dark one.
fn shade(ink: u32) -> u32 {
    let (r, g, b) = ((ink >> 16) & 0xFF, (ink >> 8) & 0xFF, ink & 0xFF);
    let lum = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    let rim = if lum >= 128.0 {
        0xFF00_0000
    } else {
        0xFFFF_FFFF
    };
    hud::alpha(rim, SHADE)
}

/// What the strip is drawn from.
pub struct Input<'a> {
    pub snap: &'a Value,
    pub look: &'static Look,
    /// what the chip's open, delete or reload said (App::foot_said)
    pub said: Option<&'a Said>,
    pub now_ms: i64,
    pub wall: Wall<'a>,
    /// config.opacity, the panel's
    pub opacity: f64,
}

/// The strip drawn.
pub struct Notes {
    pub prims: Vec<Prim>,
    pub w: f64,
    /// 0 for no line: nothing to show
    pub h: f64,
    /// a line each: its key, row, the rect it is drawn in and its tooltip
    pub items: Vec<Item>,
    /// the lines' rects, where the window takes the pointer
    pub region: Vec<[f64; 4]>,
}

/// The ask's tooltip: its chats' titles, then the ones it leaves.
fn ask_tip(snap: &Value) -> String {
    let Some(ask) = model::get(snap, "header").and_then(|h| model::get(h, "ask")) else {
        return String::new();
    };
    let mut lines: Vec<String> = model::list(ask, "titles")
        .iter()
        .map(|x| clock::text(Some(x)))
        .collect();
    lines.extend(
        model::list(ask, "left")
            .iter()
            .map(|x| clock::text(Some(x))),
    );
    lines.join("\n")
}

/// The notices in the order they are said (Add-ChatOverlayHeadNotices, the
/// reloads, Add-ChatOverlayOpenSay), each with its tooltip: the permission
/// requests first, the most urgent, then the header's notes and the ask's -
/// its tip the ask's chats - each reload with its why, then the said one, a
/// skin's line's too, in the skin's word.
pub fn rows(inp: &Input) -> Vec<(Value, String)> {
    let mut out = Vec::new();
    for p in model::permits(inp.snap) {
        out.push((model::permit_notice(p, inp.wall), String::new()));
    }
    for n in model::head_notices(inp.snap, inp.now_ms, inp.wall) {
        let tip = if eq(&s(&n, "kind"), "ask") {
            ask_tip(inp.snap)
        } else {
            String::new()
        };
        out.push((n, tip));
    }
    for rl in model::reloads(inp.snap) {
        out.push((model::reload_notice(rl), s(rl, "text")));
    }
    if let Some(say) = inp.said {
        let mut n = model::said_notice(&say.kind, &say.tone, &say.text, &say.about);
        if !say.word.is_empty() {
            n["word"] = say.word.as_str().into();
        }
        // drawn as a mark and what is left: the whole words are the tip
        let mut tip = String::new();
        if let Some((mark, words)) = brief::said_mark(&say.kind, &say.tone, &say.text) {
            n["mark"] = mark.into();
            n["brief"] = words.into();
            tip = say.text.clone();
        }
        out.push((n, tip));
    }
    out
}

/// What a line says: the first line of the notice's words, its word where
/// it has none.
fn line_text(row: &Value) -> String {
    let text = s(row, "text");
    let first = text.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        s(row, "word")
    } else {
        first.to_string()
    }
}

/// A snooze's title and time in `room`: a title too long gives way, not the
/// time it wakes, which is what the line is for.
fn short_title(m: &dyn Measure, text: String, room: f64) -> String {
    let wide = |t: &str| m.size(t, TEXT, None, 1).0 > room;
    let Some((title, until)) = text.rsplit_once(" \u{b7} ").filter(|_| wide(&text)) else {
        return text;
    };
    let mut kept: Vec<char> = title.chars().collect();
    while kept.pop().is_some() {
        let head: String = kept.iter().collect();
        let short = format!("{}\u{2026} \u{b7} {until}", head.trim_end());
        if !wide(&short) {
            return short;
        }
    }
    text
}

/// The strip at `inp`: a line a notice, from the panel's left inset, the
/// window as wide as the panel.
pub fn build(inp: &Input, m: &dyn Measure) -> Notes {
    let rows = rows(inp);
    let w = panel::width();
    let mut d = Draw::new(inp.opacity);
    let mut items = Vec::new();
    let mut region = Vec::new();
    let x = panel::X0;
    let tx = x + GLYPH + GLYPH_GAP;
    let room = (w - panel::X0 - tx).max(0.0);
    for (i, (row, tip)) in rows.into_iter().enumerate() {
        let y = i as f64 * (LINE_H + LINE_GAP);
        let tone = s(&row, "tone");
        let c = inp.look.argb(&tone);
        // a mark for words takes the tone glyph's place, not a place beside it
        let mark = s(&row, "mark");
        let (glyph, stroke) = if mark.is_empty() {
            (
                art::notice_glyph(&tone.to_ascii_lowercase()),
                art::NOTICE_STROKE,
            )
        } else {
            let shape = art::mark(&mark).xf(Xf::scale(GLYPH / 10.0, 0.0, 0.0));
            (shape, art::ICON_STROKE)
        };
        let gy = y + (LINE_H - GLYPH) / 2.0;
        for (dx, dy) in hud::RING.iter().copied().chain([(0.0, 0.0)]) {
            let ink = if (dx, dy) == (0.0, 0.0) { c } else { shade(c) };
            d.add_opt(scene::path(
                &glyph.xf(Xf::at(x + dx, gy + dy)),
                0,
                ink,
                stroke,
                true,
                true,
            ));
        }
        let brief = s(&row, "brief");
        let text = if brief.is_empty() {
            line_text(&row)
        } else if mark == "hold" {
            short_title(m, brief, room)
        } else {
            brief
        };
        let (tw, th) = m.size(&text, TEXT, None, 1);
        let tw = tw.min(room);
        let ink = inp.look.argb("text");
        let haze = hud::Haze {
            tint: 0,
            glow: 0.0,
            shade: shade(ink),
            under: &hud::RING,
            reach: &[],
        };
        hud::haze_text(
            &mut d,
            tx,
            y + (LINE_H - th) / 2.0,
            tw,
            th,
            &text,
            ink,
            &haze,
            TEXT,
            1,
        );
        let rect = [x, y, GLYPH + GLYPH_GAP + tw, LINE_H];
        let key = s(&row, "key");
        if !tip.is_empty() {
            d.add(scene::hit(
                &format!("tip:{key}"),
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                0.0,
                scene::ARROW,
                0,
            ));
        }
        region.push(rect);
        items.push(Item {
            key,
            row,
            rect,
            tile: None,
            tip,
        });
    }
    let n = items.len() as f64;
    Notes {
        prims: d.prims,
        w,
        h: if n > 0.0 {
            n * LINE_H + (n - 1.0) * LINE_GAP
        } else {
            0.0
        },
        items,
        region,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::json;

    const NOW: i64 = 1_760_000_000_000;

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    fn rich() -> Value {
        json!({
            "schema": 1, "at": NOW,
            "header": {
                "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }, { "kind": "x", "tone": "error", "text": "e" }],
                "ask": { "count": 2, "keys": ["e"], "titles": ["Fix the build"], "left": ["Docs"], "at": NOW - 600_000 },
                "reload": [{ "pid": 4321, "id": "r1", "window": "proj", "text": "Extensions changed" }]
            },
            "counts": {}, "rows": []
        })
    }

    fn said() -> Said {
        Said {
            kind: "busy".into(),
            tone: "dim".into(),
            text: "opening".into(),
            about: "a".into(),
            word: String::new(),
        }
    }

    fn input<'a>(snap: &'a Value, said: Option<&'a Said>, wall: Wall<'a>) -> Input<'a> {
        Input {
            snap,
            look: look("dark"),
            said,
            now_ms: NOW,
            wall,
            opacity: 1.0,
        }
    }

    fn keys(n: &Notes) -> Vec<String> {
        n.items.iter().map(|i| i.key.clone()).collect()
    }

    fn texts(n: &Notes) -> Vec<String> {
        n.prims
            .iter()
            .filter(|p| p.kind == 1)
            // each line's ink is last of its shade ring's copies
            .skip(hud::RING.len())
            .step_by(hud::RING.len() + 1)
            .map(|p| p.text.to_string())
            .collect()
    }

    /// The head's notes, the ask, each reload, then the said one.
    #[test]
    fn the_notes_come_head_then_reloads_then_the_said_one() {
        let (s, say) = (rich(), said());
        let wall = |ms| utc(ms);
        let n = build(&input(&s, Some(&say), &wall), &Fixed);
        assert_eq!(
            keys(&n),
            [
                "notice:memory",
                "notice:error",
                "ask",
                "reload:4321",
                "notice:said"
            ]
        );
        // the first line of the words: the ask's head, the reload's own
        let t = texts(&n);
        assert_eq!(t[0], "memory");
        assert!(t[2].ends_with("can continue"), "{t:?}");
        assert_eq!(t[3], model::reload_text(&s["header"]["reload"][0]));
        assert_eq!(t[4], "opening");
        // a line each, 16 tall and 2 apart, from the panel's left inset
        for (i, it) in n.items.iter().enumerate() {
            assert_eq!(it.rect[0], panel::X0);
            assert_eq!(it.rect[1], i as f64 * 18.0);
            assert_eq!(it.rect[3], LINE_H);
            assert_eq!(it.tile, None);
        }
        assert_eq!((n.w, n.h), (panel::width(), 5.0 * 16.0 + 4.0 * 2.0));
        assert_eq!(n.region, n.items.iter().map(|i| i.rect).collect::<Vec<_>>());
    }

    /// A skin's line says in the skin's word; with no words a notice says
    /// its word.
    #[test]
    fn a_line_without_words_says_its_word_and_a_skins_line_its_own() {
        let s = json!({ "header": {}, "rows": [] });
        let wall = |ms| utc(ms);
        let mut say = Said {
            kind: "done".into(),
            tone: "warn".into(),
            text: String::new(),
            about: "a".into(),
            word: String::new(),
        };
        let n = build(&input(&s, Some(&say), &wall), &Fixed);
        assert_eq!(texts(&n), ["NOT OPENED"]);
        say.kind = "line".into();
        say.word = "OVERLAY".into();
        say.text = "Back to work.\nsecond".into();
        let r = rows(&input(&s, Some(&say), &wall));
        assert_eq!(model::s(&r[0].0, "word"), "OVERLAY");
        assert_eq!(
            texts(&build(&input(&s, Some(&say), &wall), &Fixed)),
            ["Back to work."]
        );
    }

    /// A tip is a hit by the line's key and the item's tip: the ask's
    /// chats, the reload's why; the others have none.
    #[test]
    fn a_line_with_a_tip_takes_the_pointer_for_it() {
        let (s, say) = (rich(), said());
        let wall = |ms| utc(ms);
        let n = build(&input(&s, Some(&say), &wall), &Fixed);
        let hits: Vec<(String, f32, f32)> = n
            .prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| (p.id.to_string(), p.y, p.h))
            .collect();
        assert_eq!(
            hits,
            [
                ("tip:ask".to_string(), 36.0, 16.0),
                ("tip:reload:4321".to_string(), 54.0, 16.0)
            ]
        );
        let tip = |k: &str| n.items.iter().find(|i| i.key == k).unwrap().tip.clone();
        assert_eq!(tip("ask"), "Fix the build\nDocs");
        assert_eq!(tip("reload:4321"), "Extensions changed");
        assert_eq!(tip("notice:memory"), "");
        assert_eq!(tip("notice:said"), "");
    }

    /// No box, no wash, no frame: glyphs and texts, and the hits.
    #[test]
    fn the_strip_has_no_ground() {
        let (s, say) = (rich(), said());
        let wall = |ms| utc(ms);
        let n = build(&input(&s, Some(&say), &wall), &Fixed);
        assert!(n.prims.iter().all(|p| p.kind != 0 && p.kind != 4));
        // a glyph and a text a line, each over its shade ring's 4 copies
        let rim = hud::RING.len() + 1;
        assert_eq!(
            n.prims.iter().filter(|p| p.kind == 2).count(),
            5 * rim,
            "a glyph a line"
        );
        assert_eq!(n.prims.iter().filter(|p| p.kind == 1).count(), 5 * rim);
        // the rim of a light ink is dark, of a dark ink light
        assert_eq!(shade(0xFFF0_F0F0) & 0x00FF_FFFF, 0);
        assert_eq!(shade(0xFF20_2020) & 0x00FF_FFFF, 0x00FF_FFFF);
        // the panel's opacity is the lines'
        let mut inp = input(&s, Some(&say), &wall);
        inp.opacity = 0.5;
        let n = build(&inp, &Fixed);
        assert!(
            n.prims
                .iter()
                .filter(|p| p.kind != 3)
                .all(|p| p.opacity == 0.5)
        );
    }

    /// A line that runs past the panel's width is cut to the room there is,
    /// its rect with it.
    #[test]
    fn a_long_line_is_cut_at_the_panels_right_inset() {
        let s = json!({ "header": { "notes": [
            { "kind": "x", "tone": "warn", "text": "a short one" },
            { "kind": "x", "tone": "warn", "text": "a very long line that runs past the panel's whole width and on" }
        ] }, "rows": [] });
        let wall = |ms| utc(ms);
        let n = build(&input(&s, None, &wall), &Fixed);
        let edge = panel::width() - panel::X0;
        let [x, _, w, _] = n.items[1].rect;
        assert_eq!(x + w, edge);
        let long = n.prims.iter().rfind(|p| p.kind == 1).unwrap();
        assert_eq!(f64::from(long.x + long.w), edge);
        assert_eq!(long.lines, 1);
        // the short one is as wide as it draws, no wider
        let short = &n.items[0].rect;
        assert!(short[0] + short[2] < edge, "{short:?}");
    }

    #[test]
    fn no_notice_is_no_strip() {
        let s = json!({ "header": {}, "rows": [] });
        let wall = |ms| utc(ms);
        let n = build(&input(&s, None, &wall), &Fixed);
        assert_eq!(n.h, 0.0);
        assert!(n.prims.is_empty() && n.items.is_empty() && n.region.is_empty());
    }

    // ---- golden picture: the real measure, Slint's software renderer

    /// The strip at its dark look, every kind of line: no box behind them.
    #[test]
    fn golden_notes_strip() {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let (s, say) = (rich(), said());
        let wall = |ms| utc(ms);
        let n = build(&input(&s, Some(&say), &wall), &m);
        let (w, h) = (n.w as u32, n.h as u32);
        scene::show(&scene_, n.prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check("notes-strip", w, h, &rgb);
    }

    /// A snooze, an archive and a delete as the strip says them: a mark in
    /// the tone glyph's place, the whole words the line's tip.
    #[test]
    fn golden_notes_strip_said_marks() {
        let s = json!({ "header": {}, "rows": [] });
        let wall = |ms| utc(ms);
        for (kind, text, words) in [
            (
                "snooze",
                "snoozed 'Cast the blade' until 14:05",
                "Cast the blade \u{b7} 14:05",
            ),
            ("archive", "Archived \"Cast the blade\".", "Cast the blade"),
            ("delete", "Deleted \"Cast the blade\".", "Cast the blade"),
        ] {
            let (scene_, win) = scene::golden::scene();
            let m = scene::Measurer::new(&scene_);
            let say = Said {
                kind: kind.into(),
                tone: "dim".into(),
                text: text.into(),
                about: "a".into(),
                word: String::new(),
            };
            let n = build(&input(&s, Some(&say), &wall), &m);
            let drawn = texts(&n).remove(0);
            if kind == "snooze" {
                // the title cut to the panel, the time whole
                assert!(drawn.starts_with("Cast") && drawn.ends_with(" \u{b7} 14:05"));
                let room = panel::width() - 2.0 * panel::X0 - GLYPH - GLYPH_GAP;
                assert!(m.size(&drawn, TEXT, None, 1).0 <= room, "{drawn}");
            } else {
                assert_eq!(drawn, words);
            }
            assert_eq!(n.items[0].tip, text);
            assert_eq!(model::s(&n.items[0].row, "text"), text);
            let (w, h) = (n.w as u32, n.h as u32);
            scene::show(&scene_, n.prims);
            let rgb = scene::golden::render(&scene_, &win, w, h);
            scene::golden::check(&format!("notes-strip-{kind}"), w, h, &rgb);
        }
    }

    /// The same with a permission request: its line first, in the waiting
    /// tone.
    #[test]
    fn golden_notes_strip_permit() {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let (mut s, say) = (rich(), said());
        s["header"]["permit"] = json!([{ "job": "j1", "rid": "r1", "seq": 12,
            "title": "Fix the login", "tool": "Bash", "until": NOW }]);
        let wall = |ms| utc(ms);
        let n = build(&input(&s, Some(&say), &wall), &m);
        assert_eq!(keys(&n)[..2], ["permit:j1:r1", "notice:memory"]);
        assert_eq!(texts(&n)[0], "#12 asks: Bash");
        let (w, h) = (n.w as u32, n.h as u32);
        scene::show(&scene_, n.prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check("notes-strip-permit", w, h, &rgb);
    }
}
