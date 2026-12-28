// A text's letters as outlines, for the visor (visor.rs, bend_text): the
// software renderer cannot turn or shear a text, so a line the visor bends
// visibly is drawn as the paths of its letters, every point moved by the
// visor's map - the letters shear as the game's do, their stems upright.
// The face is the one Slint draws the text in, found in Slint's own font
// collection (fontique), and its outlines read with skrifa. Unhinted, so
// kept for texts big enough not to go soft (visor::OUTLINE_MIN).

use std::cell::RefCell;
use std::collections::HashMap;

use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider, Tag};
use slint::fontique_011::fontique;

use crate::art::P;

/// A letter's outline: its figures, closed, about its origin on the
/// baseline, y down, in units.
pub type Letter = Vec<(Vec<P>, bool)>;

/// A face found: its file, the font's index in it and its variation.
struct Face {
    blob: fontique::Blob<u8>,
    index: u32,
    vary: Vec<(Tag, f32)>,
}

type Key = (String, i32);

thread_local! {
    static FACES: RefCell<HashMap<Key, Option<Face>>> = RefCell::new(HashMap::new());
    static LETTERS: RefCell<HashMap<(Key, i32, char), Option<Letter>>> =
        RefCell::new(HashMap::new());
}

/// The face Slint draws `family` ('' the scene's Segoe UI) at `weight` in.
/// One the system lacks (Segoe UI on a Mac) Slint draws in its collection's
/// sans-serif, then its system face, and so the outlines come from those: a
/// guessed name would not be the face the letters were measured in.
fn find(family: &str, weight: i32) -> Option<Face> {
    let name = if family.is_empty() {
        "Segoe UI"
    } else {
        family
    };
    let mut collection = slint::fontique_011::shared_collection();
    let fam = collection.family_by_name(name).or_else(|| {
        [
            fontique::GenericFamily::SansSerif,
            fontique::GenericFamily::SystemUi,
        ]
        .into_iter()
        .find_map(|generic| {
            let id = collection.generic_families(generic).next()?;
            collection.family(id)
        })
    })?;
    let (width, style, weight) = (
        fontique::FontWidth::NORMAL,
        fontique::FontStyle::Normal,
        fontique::FontWeight::new(weight as f32),
    );
    let info = fam.match_font(width, style, weight, false)?;
    let vary = info
        .synthesis(width, style, weight)
        .variation_settings()
        .iter()
        .map(|(t, v)| (Tag::new(&t.to_be_bytes()), *v))
        .collect();
    Some(Face {
        blob: info.load(None)?,
        index: info.index(),
        vary,
    })
}

/// Flattens a letter's curves into lines: a curve in 6.
#[derive(Default)]
struct Pen {
    figures: Letter,
    at: P,
}

const STEPS: usize = 6;

impl Pen {
    fn to(&mut self, p: P) {
        if let Some((pts, _)) = self.figures.last_mut() {
            pts.push(p);
        }
        self.at = p;
    }
}

// skrifa's y is up; the scene's down
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = (f64::from(x), -f64::from(y));
        self.figures.push((vec![p], true));
        self.at = p;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.to((f64::from(x), -f64::from(y)));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, c) = (self.at, (f64::from(cx), -f64::from(cy)));
        let b = (f64::from(x), -f64::from(y));
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let u = 1.0 - t;
            self.to((
                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
            ));
        }
    }
    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let a = self.at;
        let c0 = (f64::from(c0x), -f64::from(c0y));
        let c1 = (f64::from(c1x), -f64::from(c1y));
        let b = (f64::from(x), -f64::from(y));
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let u = 1.0 - t;
            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.to((
                k0 * a.0 + k1 * c0.0 + k2 * c1.0 + k3 * b.0,
                k0 * a.1 + k1 * c0.1 + k2 * c1.1 + k3 * b.1,
            ));
        }
    }
    fn close(&mut self) {}
}

/// The ascent of the face at `size` - where Slint puts a top-aligned line's
/// baseline below its top (the software renderer's line is ascent less
/// descent tall, no gap) - and each letter of `text`'s outline. None when
/// the face is not found or neither it nor a FALLBACKS face has a letter
/// (emoji): Slint would draw that one in a face this does not follow.
pub fn letters(family: &str, weight: i32, size: f64, text: &str) -> Option<(f64, Vec<Letter>)> {
    let key: Key = (family.to_string(), weight);
    let ascent = face_ascent(&key, size)?;
    let mut out = Vec::new();
    for ch in text.chars() {
        // an invisible mark draws nothing; it keeps its place in the list,
        // which visor::bend_text pairs with each char's measured start
        if invisible(ch) {
            out.push(Letter::new());
            continue;
        }
        // a letter the face lacks (Hangul in the hud face) is taken from
        // the first face of FALLBACKS that has it; its place along
        // the line is Slint's own measure (visor::bend_text)
        let letter = outline(&key, size, ch).or_else(|| {
            FALLBACKS
                .iter()
                .find_map(|f| outline(&(f.to_string(), weight), size, ch))
        })?;
        out.push(letter);
    }
    Some((ascent, out))
}

/// How far a text's box stands above its capitals' top in the face drawn
/// for `family` at `weight`, per unit of its size: the ascent less the
/// capitals. None for a face that does not say its capitals' height.
#[cfg_attr(windows, allow(dead_code))]
pub fn cap_drop(family: &str, weight: i32) -> Option<f64> {
    with_font(&(family.to_string(), weight), |font, loc| {
        let m = font.metrics(Size::new(100.0), &loc);
        Some(f64::from(m.ascent - m.cap_height?) / 100.0)
    })
}

/// The faces Windows draws a letter in when the text's own face lacks it:
/// Korean, Japanese, Chinese, then symbols. Not emoji: their colour faces
/// and joined sequences need shaping this per-letter outline does not do.
#[cfg(windows)]
const FALLBACKS: &[&str] = &[
    "Malgun Gothic",
    "Yu Gothic",
    "Microsoft YaHei",
    "Segoe UI Symbol",
];

/// A Mac's: the scene's own face first ('', what stands in for Segoe UI),
/// as Slint tries it before a script's face. Not PingFang: fontique cannot
/// draw its outlines, and takes Heiti in its place.
#[cfg(not(windows))]
const FALLBACKS: &[&str] = &[
    "",
    "Apple SD Gothic Neo",
    "Hiragino Sans",
    "Hiragino Sans GB",
    "Heiti TC",
    "Apple Symbols",
];

/// Marks that draw nothing: variation selectors, zero-width space, joiners
/// and the word joiner / BOM.
fn invisible(ch: char) -> bool {
    matches!(ch, '\u{FE00}'..='\u{FE0F}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}')
}

/// Runs `f` on the font `key` names, found once.
fn with_font<R>(
    key: &Key,
    f: impl FnOnce(&FontRef, skrifa::instance::Location) -> Option<R>,
) -> Option<R> {
    FACES.with(|faces| {
        let mut faces = faces.borrow_mut();
        let face = faces
            .entry(key.clone())
            .or_insert_with(|| find(&key.0, key.1))
            .as_ref()?;
        let font = FontRef::from_index(face.blob.as_ref(), face.index).ok()?;
        let loc = font.axes().location(face.vary.iter().copied());
        f(&font, loc)
    })
}

fn face_ascent(key: &Key, size: f64) -> Option<f64> {
    with_font(key, |font, loc| {
        Some(f64::from(font.metrics(Size::new(size as f32), &loc).ascent))
    })
}

/// `ch`'s outline in the face `key` names, cached; None when it lacks it.
fn outline(key: &Key, size: f64, ch: char) -> Option<Letter> {
    let sz = (size * 100.0) as i32;
    let id = (key.clone(), sz, ch);
    if let Some(l) = LETTERS.with(|c| c.borrow().get(&id).cloned()) {
        return l;
    }
    let letter = with_font(key, |font, loc| {
        let at = Size::new(size as f32);
        let gid = font.charmap().map(ch)?;
        let glyph = font.outline_glyphs().get(gid)?;
        let mut pen = Pen::default();
        glyph
            .draw(DrawSettings::unhinted(at, &loc), &mut pen)
            .ok()?;
        Some(pen.figures)
    });
    LETTERS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 4000 {
            *c = HashMap::new();
        }
        c.insert(id, letter.clone());
    });
    letter
}

#[cfg(test)]
mod tests {
    use super::*;

    // one test: the font collection starts Slint's backend, which a test
    // run can start on one thread only
    #[test]
    fn missing_letters_take_fallbacks() {
        // the off-screen platform first: on a Mac the backend the font
        // collection would start belongs to the main thread
        let _scene = crate::scene::golden::scene();
        // a face the system lacks is outlined in the one Slint draws then
        let (_, l) = letters("chatq no such face", 400, 20.0, "Ab").expect("outlined");
        assert!(l.iter().all(|x| !x.is_empty()));
        // and the capitals' drop is read from a face's own metrics
        let drop = cap_drop("Rajdhani", 600).expect("Rajdhani's metrics");
        assert!((0.05..0.6).contains(&drop), "{drop}");
        // the hud face lacks Hangul; the line still comes back whole
        let (_, l) = letters("", 400, 20.0, "암호화 키 Excel").expect("outlined");
        assert_eq!(l.len(), 11);
        assert!(!l[0].is_empty(), "Hangul letter has figures");

        // kana, a Chinese character, an arrow: each from a fallback face
        let (_, l) = letters("", 400, 20.0, "かな漢→").expect("outlined");
        assert!(l.iter().all(|x| !x.is_empty()));

        // a variation selector and a joiner draw nothing, not fail the line
        let (_, l) = letters("", 400, 20.0, "a\u{FE0F}b\u{200D}").expect("outlined");
        assert_eq!(l.len(), 4);
        assert!(l[1].is_empty() && l[3].is_empty() && !l[2].is_empty());
    }
}
