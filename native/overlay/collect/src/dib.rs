//! A clipboard's bitmap as a .png file: what the console's paste and
//! chatq-cli's -Paste make of a CF_DIB or CF_DIBV5.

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
