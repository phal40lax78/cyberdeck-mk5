// What a paste brings (K33): the WPF console's `Get-ChatConsoleClipboard`
// order, and the bitmap a screenshot leaves as a .png. Pure - sys.rs reads the
// real clipboard into a [Clip] with [paste_kind], and the test seam
// (`clip <file>` in drive.rs) builds the same [Clip] through the same order,
// so a test of the order is a test of the real one.
//
// The seam file is JSON: {"files": [paths], "text": true, "png": <a .png
// file>, "bmp": <a .bmp file>}. Each key present is a format the clipboard
// "has"; the file a path names is that format's bytes.

use std::path::PathBuf;

use serde_json::Value;

/// A format a paste may bring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    Files,
    Text,
    Png,
    Bitmap,
}

/// What a paste takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paste {
    Files,
    /// the box pastes it itself
    Text,
    Png,
    Bitmap,
    Nothing,
}

/// `Get-ChatConsoleClipboard`'s order: files copied in
/// Explorer; then text, which wins over a picture since cells copied from
/// Excel bring a picture of themselves along; then a PNG as the Snipping Tool
/// writes it; then a bitmap.
pub fn paste_kind(has: impl Fn(Fmt) -> bool) -> Paste {
    if has(Fmt::Files) {
        Paste::Files
    } else if has(Fmt::Text) {
        Paste::Text
    } else if has(Fmt::Png) {
        Paste::Png
    } else if has(Fmt::Bitmap) {
        Paste::Bitmap
    } else {
        Paste::Nothing
    }
}

/// The clipboard as a paste reads it.
#[derive(Debug, PartialEq, Eq)]
pub enum Clip {
    Files(Vec<PathBuf>),
    /// a PNG file's bytes, as the Snipping Tool puts them
    Png(Vec<u8>),
    /// a packed DIB: [dib_to_png] makes a file of it
    Dib(Vec<u8>),
    /// the box's own to paste
    Text,
    Nothing,
}

impl Clip {
    /// What `text paste` says of a paste: the kind, and how many files.
    pub fn word(&self) -> String {
        match self {
            Clip::Files(f) => format!("files {}", f.len()),
            Clip::Png(_) => "png".into(),
            Clip::Dib(_) => "bitmap".into(),
            Clip::Text => "text".into(),
            Clip::Nothing => "nothing".into(),
        }
    }
}

/// The clipboard a seam file stands for.
pub fn from_seam(json: &str) -> Result<Clip, String> {
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("the clipboard seam is not json: {e}"))?;
    let files: Vec<PathBuf> = v
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    let path_of = |k: &str| v.get(k).and_then(Value::as_str).map(PathBuf::from);
    let (png, bmp) = (path_of("png"), path_of("bmp"));
    let text = v.get("text").and_then(Value::as_bool).unwrap_or(false);
    let read = |p: &PathBuf| {
        std::fs::read(p)
            .map_err(|e| format!("the clipboard seam's {} is not read: {e}", p.display()))
    };
    Ok(
        match paste_kind(|f| match f {
            Fmt::Files => !files.is_empty(),
            Fmt::Text => text,
            Fmt::Png => png.is_some(),
            Fmt::Bitmap => bmp.is_some(),
        }) {
            Paste::Files => Clip::Files(files),
            Paste::Text => Clip::Text,
            Paste::Png => Clip::Png(read(&png.expect("png"))?),
            // a .bmp file is a DIB with a 14-byte file header in front
            Paste::Bitmap => {
                let b = read(&bmp.expect("bmp"))?;
                Clip::Dib(b.get(14..).map(<[u8]>::to_vec).unwrap_or_default())
            }
            Paste::Nothing => Clip::Nothing,
        },
    )
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

/// A mask's channel as 0..=255: its bits shifted down and scaled up.
fn channel(px: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    let v = (px & mask) >> shift;
    (u64::from(v) * 255 / u64::from(max)) as u8
}

/// A packed DIB (what CF_DIB holds) as the bytes of a .png file: what
/// `Add-ChatConsoleImage` is given when WPF's
/// `PngBitmapEncoder` has encoded the clipboard's image. Handles the
/// uncompressed forms a screenshot comes in - 1, 4 and 8 bits with a palette,
/// 16 (555 or masks), 24 and 32, top-down or bottom-up. Every pixel is opaque:
/// a 32-bit DIB's fourth byte is unused in the ones Windows makes for CF_DIB
/// (and WPF reads it as `Bgr32`, which ignores it too).
pub fn dib_to_png(dib: &[u8]) -> Result<Vec<u8>, String> {
    let short = || "the bitmap is cut short".to_string();
    let header = u32_at(dib, 0).ok_or_else(short)? as usize;
    if header < 40 {
        return Err("a bitmap this console cannot read (an old header)".into());
    }
    let width = u32_at(dib, 4).ok_or_else(short)? as i32;
    let height = u32_at(dib, 8).ok_or_else(short)? as i32;
    let bits = usize::from(u16_at(dib, 14).ok_or_else(short)?);
    let compression = u32_at(dib, 16).ok_or_else(short)?;
    let used = u32_at(dib, 32).ok_or_else(short)? as usize;
    if width <= 0 || height == 0 || width > 32_767 || height.unsigned_abs() > 32_767 {
        return Err("a bitmap with no size".into());
    }
    // BI_RGB, BI_BITFIELDS
    if compression != 0 && compression != 3 {
        return Err(format!(
            "a bitmap this console cannot read (compression {compression})"
        ));
    }
    if !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) {
        return Err(format!("a bitmap this console cannot read ({bits} bits)"));
    }
    // the masks: three after a 40-byte header, inside a longer one
    let mut at = header;
    let masks = if compression == 3 {
        if header == 40 {
            at += 12;
        }
        [
            u32_at(dib, 40).ok_or_else(short)?,
            u32_at(dib, 44).ok_or_else(short)?,
            u32_at(dib, 48).ok_or_else(short)?,
        ]
    } else if bits == 16 {
        [0x7c00, 0x03e0, 0x001f]
    } else {
        [0x00ff_0000, 0x0000_ff00, 0x0000_00ff]
    };
    let palette: Vec<[u8; 3]> = if bits <= 8 {
        let n = if used == 0 { 1usize << bits } else { used };
        let table = dib.get(at..at + 4 * n).ok_or_else(short)?;
        at += 4 * n;
        table.chunks(4).map(|c| [c[2], c[1], c[0]]).collect()
    } else {
        Vec::new()
    };
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let stride = (w * bits).div_ceil(32) * 4;
    let data = dib.get(at..).ok_or_else(short)?;
    if data.len() < stride * h {
        return Err(short());
    }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        // bottom-up unless the height is negative
        let row = &data[(if height > 0 { h - 1 - y } else { y }) * stride..][..stride];
        for x in 0..w {
            let px = match bits {
                1 => {
                    let i = usize::from((row[x / 8] >> (7 - x % 8)) & 1);
                    palette.get(i).copied().unwrap_or([0; 3])
                }
                4 => {
                    let b = row[x / 2];
                    let i = usize::from(if x % 2 == 0 { b >> 4 } else { b & 15 });
                    palette.get(i).copied().unwrap_or([0; 3])
                }
                8 => palette.get(usize::from(row[x])).copied().unwrap_or([0; 3]),
                16 => {
                    let v = u32::from(u16::from_le_bytes([row[2 * x], row[2 * x + 1]]));
                    [
                        channel(v, masks[0]),
                        channel(v, masks[1]),
                        channel(v, masks[2]),
                    ]
                }
                24 => [row[3 * x + 2], row[3 * x + 1], row[3 * x]],
                _ => {
                    let v = u32::from_le_bytes([
                        row[4 * x],
                        row[4 * x + 1],
                        row[4 * x + 2],
                        row[4 * x + 3],
                    ]);
                    [
                        channel(v, masks[0]),
                        channel(v, masks[1]),
                        channel(v, masks[2]),
                    ]
                }
            };
            rgb.extend_from_slice(&px);
        }
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut wr| wr.write_image_data(&rgb))
        .map_err(|e| format!("the bitmap was not encoded: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(has: &[Fmt]) -> Paste {
        paste_kind(|f| has.contains(&f))
    }

    /// A DIB header of 40 bytes.
    fn header(w: i32, h: i32, bits: u16, compression: u32, used: u32) -> Vec<u8> {
        let mut d = vec![0u8; 40];
        d[0] = 40;
        d[4..8].copy_from_slice(&w.to_le_bytes());
        d[8..12].copy_from_slice(&h.to_le_bytes());
        d[12] = 1;
        d[14..16].copy_from_slice(&bits.to_le_bytes());
        d[16..20].copy_from_slice(&compression.to_le_bytes());
        d[32..36].copy_from_slice(&used.to_le_bytes());
        d
    }

    /// The pixels of a .png, row by row, as r, g, b.
    fn pixels(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let dec = png::Decoder::new(std::io::Cursor::new(png));
        let mut r = dec.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    #[test]
    fn the_clipboard_is_read_in_the_wpf_consoles_order() {
        // Explorer's copy: a file list, no text
        assert_eq!(kind(&[Fmt::Files]), Paste::Files);
        // the Snipping Tool: a PNG and the bitmap
        assert_eq!(kind(&[Fmt::Png, Fmt::Bitmap]), Paste::Png);
        // a bitmap alone (Print Screen)
        assert_eq!(kind(&[Fmt::Bitmap]), Paste::Bitmap);
        // Excel's cells: text and a picture of them; text wins
        assert_eq!(kind(&[Fmt::Text, Fmt::Bitmap, Fmt::Png]), Paste::Text);
        // files win over anything
        assert_eq!(kind(&[Fmt::Text, Fmt::Files, Fmt::Png]), Paste::Files);
        assert_eq!(kind(&[]), Paste::Nothing);
    }

    #[test]
    fn a_seam_is_read_in_the_same_order() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("clip-test");
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("seam.png");
        std::fs::write(&png, b"PNGBYTES").unwrap();
        let p = png.to_string_lossy().replace('\\', "\\\\");
        // a picture and text: the text wins, the box pastes it
        let both = format!(r#"{{"text": true, "png": "{p}"}}"#);
        assert_eq!(from_seam(&both), Ok(Clip::Text));
        // a picture alone is taken, its bytes as the file has them
        let one = format!(r#"{{"png": "{p}"}}"#);
        assert_eq!(from_seam(&one), Ok(Clip::Png(b"PNGBYTES".to_vec())));
        // files win over both
        let all = format!(r#"{{"files": ["C:\\a.txt"], "text": true, "png": "{p}"}}"#);
        assert_eq!(
            from_seam(&all),
            Ok(Clip::Files(vec![PathBuf::from(r"C:\a.txt")]))
        );
        assert_eq!(from_seam("{}"), Ok(Clip::Nothing));
        assert!(from_seam("not json").is_err());
        assert!(from_seam(r#"{"png": "C:\\no\\such.png"}"#).is_err());
        // a bitmap file is a DIB behind a 14-byte header
        let mut bmp = vec![0u8; 14];
        bmp.extend_from_slice(&[1, 2, 3]);
        let b = dir.join("seam.bmp");
        std::fs::write(&b, &bmp).unwrap();
        let q = b.to_string_lossy().replace('\\', "\\\\");
        assert_eq!(
            from_seam(&format!(r#"{{"bmp": "{q}"}}"#)),
            Ok(Clip::Dib(vec![1, 2, 3]))
        );
    }

    #[test]
    fn a_24_bit_dib_is_read_bottom_up_and_a_negative_height_top_down() {
        // 2 x 2: rows of two BGR pixels padded to 8 bytes, the bottom row first
        let mut d = header(2, 2, 24, 0, 0);
        // bottom row: red, green
        d.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
        // top row: blue, white
        d.extend_from_slice(&[255, 0, 0, 255, 255, 255, 0, 0]);
        let (w, h, px) = pixels(&dib_to_png(&d).unwrap());
        assert_eq!((w, h), (2, 2));
        assert_eq!(
            px,
            [
                0, 0, 255, 255, 255, 255, /* top */ 255, 0, 0, 0, 255, 0 /* bottom */
            ]
        );
        // the same rows with a negative height are top-down
        let mut t = header(2, -2, 24, 0, 0);
        t.extend_from_slice(&d[40..]);
        let (_, _, px) = pixels(&dib_to_png(&t).unwrap());
        assert_eq!(
            px,
            [
                255, 0, 0, 0, 255, 0, /* first row as stored */ 0, 0, 255, 255, 255, 255
            ]
        );
    }

    #[test]
    fn a_32_bit_dib_with_masks_and_an_8_bit_one_with_a_palette_are_read() {
        // BI_BITFIELDS, the usual masks, one pixel: 0x00 R=10 G=20 B=30
        let mut d = header(1, 1, 32, 3, 0);
        for m in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff] {
            d.extend_from_slice(&m.to_le_bytes());
        }
        d.extend_from_slice(&[30, 20, 10, 0]);
        assert_eq!(pixels(&dib_to_png(&d).unwrap()).2, [10, 20, 30]);
        // 8 bits: a palette of two (BGRX), two pixels in a row padded to 4
        let mut p = header(2, 1, 8, 0, 2);
        p.extend_from_slice(&[1, 2, 3, 0, 40, 50, 60, 0]);
        p.extend_from_slice(&[1, 0, 0, 0]);
        assert_eq!(pixels(&dib_to_png(&p).unwrap()).2, [60, 50, 40, 3, 2, 1]);
        // 1 bit: eight pixels in a byte, the first the high bit
        let mut o = header(2, 1, 1, 0, 2);
        o.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
        o.extend_from_slice(&[0b0100_0000, 0, 0, 0]);
        assert_eq!(pixels(&dib_to_png(&o).unwrap()).2, [0, 0, 0, 255, 255, 255]);
        // 16 bits, 5-5-5: full red
        let mut s = header(1, 1, 16, 0, 0);
        s.extend_from_slice(&[0x00, 0x7c, 0, 0]);
        assert_eq!(pixels(&dib_to_png(&s).unwrap()).2, [255, 0, 0]);
    }

    #[test]
    fn a_dib_that_cannot_be_read_says_why() {
        assert!(dib_to_png(&[]).unwrap_err().contains("cut short"));
        let mut d = header(2, 2, 24, 0, 0);
        assert!(dib_to_png(&d).unwrap_err().contains("cut short"));
        d[16] = 1; // BI_RLE8
        assert!(dib_to_png(&d).unwrap_err().contains("compression 1"));
        assert!(
            dib_to_png(&header(0, 2, 24, 0, 0))
                .unwrap_err()
                .contains("no size")
        );
        assert!(
            dib_to_png(&header(2, 2, 7, 0, 0))
                .unwrap_err()
                .contains("7 bits")
        );
    }
}
