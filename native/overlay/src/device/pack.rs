// A skin pack turned into the device's pack, `.cqs` version 1
// (docs/desk-device-spec.md 9.1 and 9.3; docs/skin-pack.md, "The device
// pack"): every frame of every mood that loaded and of the swap atlas,
// on black, 320x256, a JPEG each, behind a manifest and a frame table, with a SHA-256 at the
// end. The link calls [build] from a worker thread, and packcli's
// `--skin-device` is the same call. native/vectors/device-pack.json pins the
// container (tests/vectors/device-pack.ps1), for this and for the firmware.
//
// The encoder is Windows' own, through WIC: baseline, 4:2:0, quality 0.8. The
// `image` crate in the lock (Slint's) encodes 4:4:4 only - its JpegEncoder's
// components are all h 1, v 1 - which the device decodes slower, and the crate
// `jpeg-encoder` carries the IJG licence, which deny.toml does not allow.

use std::collections::BTreeMap;
use std::path::Path;

use chatq_core::fsx::sha256_hex;
use serde_json::{Map, Value, json};

use crate::skin::{self, AtlasMeta, Mood, Play, Skin};
use crate::{anim, hud, look};

/// The device's frame.
const W: usize = 320;
const H: usize = 256;
const QUALITY: f32 = 0.8;
/// The qualities tried after it for a pack over [SMALL], the first that fits
/// taken: where none does, the pack is [QUALITY]'s, for a device with the room.
const LESS: [f32; 2] = [0.72, 0.64];
/// What every device takes, a full one too (transfer.rs, SMALL_MAX).
const SMALL: usize = 3 * 1024 * 1024;
/// A cropped picture fades out over this many pixels at its edges, so a dot
/// the crop cuts through has no straight side on the black screen.
const FADE: usize = 14;
/// This converter's own version, part of `src`: raised whenever its output
/// would change.
const CONV: u32 = 3;
/// What a frame is laid over, 0xRRGGBB: the device's screens are black, so the
/// frame has no edge there, and black pixels of an AMOLED are off. The pack's
/// box colour is the speech box's, not this.
const GROUND: u32 = 0;
/// The limits (spec 9.3). 120 frames a mood is the loader's own
/// (skin::MAX_FRAMES); the 16 MB device's 3 MB is the caller's.
const MAX_FRAME: usize = 48 * 1024;
const MAX_FILE: usize = 6 * 1024 * 1024;
const MAX_MANIFEST: usize = 16 * 1024;
/// The longest id the device takes a file for (spec 6.4).
const MAX_ID: usize = 32;
/// A pack's own `.cqs`, sent as it is in place of a conversion: how a pack
/// looks different on the device than on the PC, which never shows it.
pub const READY: &str = "device.cqs";

#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub id: String,
    pub src: String,
    pub frames: u32,
    pub bytes: Vec<u8>,
}

impl Pack {
    /// The moods in the file, from its own manifest.
    pub fn moods(&self) -> Vec<String> {
        let m = u32::from_le_bytes(self.bytes[8..12].try_into().expect("the head")) as usize;
        let v: Value = serde_json::from_slice(&self.bytes[16..16 + m]).expect("our own manifest");
        v["moods"]
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default()
    }
}

/// A skin read for the converter: what `src` is made of.
struct Source {
    /// the speech box's colour, 0xRRGGBB
    plate: u32,
    /// each mood that loaded, in Mood::ALL's order, and its PNG
    sheets: Vec<(Mood, Vec<u8>)>,
    /// the swap atlas's PNG, if the pack has one that passed
    swap: Option<Vec<u8>>,
    src: String,
}

/// The pack `id` of the data folder as a `.cqs`. The Err is a sentence for
/// the user. An unknown id is an Err, never the built-in skin.
pub fn build(data: &Path, id: &str) -> Result<Pack, String> {
    let skin = load(data, id)?;
    if let Some(p) = ready_made(&skin) {
        return Ok(p);
    }
    let source = read(&skin)?;
    let whole = made(&skin, &source, QUALITY)?;
    if whole.bytes.len() > SMALL {
        for q in LESS {
            let p = made(&skin, &source, q)?;
            if p.bytes.len() <= SMALL {
                return Ok(p);
            }
        }
    }
    Ok(whole)
}

/// The pack at one JPEG quality.
fn made(skin: &Skin, source: &Source, q: f32) -> Result<Pack, String> {
    let Source {
        plate,
        sheets,
        swap,
        src,
    } = source;
    let crop = skin.manifest.device;
    let encoder = wic::Wic::new()?;
    let mut frames = Vec::new();
    let mut moods = Map::new();
    for (mood, png) in sheets {
        let name = mood.as_str();
        let meta = &skin.atlas(*mood).expect("a mood that loaded").meta;
        let sheet = anim::decode_straight(png, meta)
            .map_err(|e| format!("The skin's moods/{name}.png {e}."))?;
        let play = match meta.play {
            Play::Loop => "loop",
            Play::Pingpong => "pingpong",
        };
        moods.insert(
            name.into(),
            json!({"first": frames.len(), "frames": meta.frames, "fps": meta.fps, "play": play}),
        );
        encode(&encoder, &sheet, meta, crop, q, name, &mut frames)?;
    }
    // one that does not decode is no swap, as on the stage
    let mut swap_clip = None;
    if let (Some(png), Some(atlas)) = (swap, skin.swap()) {
        let meta = &atlas.meta;
        if let Ok(sheet) = anim::decode_straight(png, meta) {
            swap_clip =
                Some(json!({"first": frames.len(), "frames": meta.frames, "fps": meta.fps}));
            encode(&encoder, &sheet, meta, crop, q, skin::SWAP, &mut frames)?;
        }
    }

    let m = &skin.manifest;
    let colours = hud::Colours::of(look::look("dark"), &m.colours);
    // every mood's frame is the mascot at its scale, as the loader holds it
    let (w, h) = (m.mascot.w * m.mascot.scale, m.mascot.h * m.mascot.scale);
    let [cx, cy, cw, ch] = crop.unwrap_or([0, 0, w, h]);
    let (dw, dh, dx, dy) = fit(cw as usize, ch as usize);
    let at = mouth(skin);
    let at = (
        ((at.0 * f64::from(w) - f64::from(cx)) / f64::from(cw)).clamp(0.0, 1.0),
        ((at.1 * f64::from(h) - f64::from(cy)) / f64::from(ch)).clamp(0.0, 1.0),
    );
    let fallback: Map<String, Value> = m
        .fallback
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), json!(v.as_str())))
        .collect();
    let mut manifest = json!({
        "v": 1,
        "id": m.id,
        "name": m.name,
        "version": m.version,
        "src": src,
        "conv": CONV,
        "w": W,
        "h": H,
        "q": percent(q),
        "colours": {
            "text": rgb(colours.text),
            "name": rgb(colours.name),
            "box": rgb(*plate),
            "primary": rgb(colours.primary),
        },
        "maxChars": m.max_chars,
        "mouth": [
            (dx as f64 + at.0 * dw as f64).round() as i64,
            (dy as f64 + at.1 * dh as f64).round() as i64,
        ],
        "moods": moods,
        "fallback": fallback,
    });
    if let Some(clip) = swap_clip {
        manifest["swap"] = clip;
    }
    Ok(Pack {
        id: m.id.clone(),
        src: src.clone(),
        frames: frames.len() as u32,
        bytes: container(manifest.to_string().as_bytes(), &frames)?,
    })
}

/// Every frame of a sheet as a JPEG, onto `frames`.
fn encode(
    encoder: &wic::Wic,
    sheet: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    meta: &AtlasMeta,
    crop: Option<[u32; 4]>,
    q: f32,
    name: &str,
    frames: &mut Vec<Vec<u8>>,
) -> Result<(), String> {
    for i in 0..meta.frames {
        let [x, y, w, h] = meta.clip(i);
        let clip = crop.map_or([x, y, w, h], |[cx, cy, cw, ch]| [x + cx, y + cy, cw, ch]);
        let mut bgr = picture(sheet.as_bytes(), sheet.width() as usize, clip, GROUND);
        if crop.is_some() {
            fade(&mut bgr);
        }
        let jpeg = encoder.jpeg(&bgr, W as u32, H as u32, q)?;
        if jpeg.len() > MAX_FRAME {
            return Err(format!(
                "Frame {i} of {name} is {} bytes as a JPEG, over the device's limit of 48 KB a frame.",
                jpeg.len()
            ));
        }
        frames.push(jpeg);
    }
    Ok(())
}

/// The `src` [build] would write, with no frame decoded or encoded.
// the link's, to tell whether the device's pack is this one
pub fn src_of(data: &Path, id: &str) -> Result<String, String> {
    let skin = load(data, id)?;
    match ready_made(&skin) {
        Some(p) => Ok(p.src),
        None => Ok(read(&skin)?.src),
    }
}

/// The manifest of a whole `.cqs`: its head is right and its own hash holds.
pub fn manifest_of(b: &[u8]) -> Option<Value> {
    let end = b.len().checked_sub(32)?;
    let m = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?) as usize;
    let tail: String = b[end..].iter().map(|x| format!("{x:02x}")).collect();
    if !b.starts_with(b"CQSK") || sha256_hex(&b[..end]) != tail {
        return None;
    }
    serde_json::from_slice(b.get(16..m.checked_add(16)?)?).ok()
}

/// The skin's own [READY] file, where it has one that is whole and of this
/// very pack. One that is not is passed over with a log line, so a pack whose
/// art moved on without it is converted, not shown as it was.
fn ready_made(skin: &Skin) -> Option<Pack> {
    let path = skin.dir.as_ref()?.join(READY);
    let size = std::fs::metadata(&path).ok()?.len();
    let m = &skin.manifest;
    let taken = if size > MAX_FILE as u64 {
        Err("over 6 MB")
    } else {
        std::fs::read(&path)
            .map_err(|_| "not readable")
            .and_then(|bytes| {
                let v = manifest_of(&bytes).ok_or("not a whole device pack")?;
                if v["id"] != m.id.as_str() || v["version"] != json!(m.version) {
                    return Err("made from another pack or version");
                }
                let src = v["src"]
                    .as_str()
                    .filter(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                    .ok_or("its src is not 16 hex characters")?;
                Ok(Pack {
                    id: m.id.clone(),
                    src: src.to_string(),
                    frames: u32::from_le_bytes(bytes[12..16].try_into().expect("the head")),
                    bytes,
                })
            })
    };
    taken
        .map_err(|why| {
            crate::selflog::line(&format!("skin {}: {READY}: {why}; converted", m.id));
        })
        .ok()
}

fn load(data: &Path, id: &str) -> Result<Skin, String> {
    let skin = skin::load(data, id).map_err(|e| format!("The skin {id} does not load: {e}."))?;
    if id.len() > MAX_ID {
        return Err(format!(
            "The skin's id {id} is over {MAX_ID} characters, too long for the device."
        ));
    }
    Ok(skin)
}

fn read(skin: &Skin) -> Result<Source, String> {
    let file = |rel: &str| {
        match &skin.dir {
            None => skin::builtin_file(rel).map(<[u8]>::to_vec),
            Some(d) => std::fs::read(d.join(rel)).ok(),
        }
        .ok_or_else(|| format!("The skin's {rel} cannot be read."))
    };
    // the box colour: the pack's own, else the built-in skin's
    let plate = skin
        .manifest
        .colours
        .get("box")
        .and_then(|v| hud::hex6(v))
        .or_else(|| hud::hex6(Skin::default().manifest.colours.get("box")?))
        .expect("the built-in skin has a box colour");

    // by name, the order the hash takes them in
    let mut files = BTreeMap::from([("skin.json".to_string(), file("skin.json")?)]);
    let mut sheets = Vec::new();
    for mood in skin.moods() {
        let (json, png) = (
            format!("moods/{}.json", mood.as_str()),
            format!("moods/{}.png", mood.as_str()),
        );
        let bytes = file(&png)?;
        files.insert(json.clone(), file(&json)?);
        files.insert(png, bytes.clone());
        sheets.push((mood, bytes));
    }
    // in the hash too, so a pack that gains a swap is another pack
    let swap = match skin.swap() {
        Some(_) => {
            let (json, png) = (
                format!("moods/{}.json", skin::SWAP),
                format!("moods/{}.png", skin::SWAP),
            );
            let bytes = file(&png)?;
            files.insert(json.clone(), file(&json)?);
            files.insert(png, bytes.clone());
            Some(bytes)
        }
        None => None,
    };
    let mut over = format!(
        "conv {CONV}\nw {W}\nh {H}\nq {}\nbox {}\n",
        percent(QUALITY),
        rgb(plate)
    )
    .into_bytes();
    for (name, bytes) in &files {
        over.extend(format!("{name} {}\n", bytes.len()).into_bytes());
        over.extend_from_slice(bytes);
    }
    let src = sha256_hex(&over)[..16].to_string();
    Ok(Source {
        plate,
        sheets,
        swap,
        src,
    })
}

/// A quality as the manifest says it, of 100.
fn percent(q: f32) -> u32 {
    (q * 100.0).round() as u32
}

fn rgb(argb: u32) -> String {
    format!("#{:06X}", argb & 0x00FF_FFFF)
}

/// Where the speech box's tail points, as fractions of a frame:
/// app/stage.rs's mouth_of, restated (private there; its test holds the two
/// together).
pub(crate) fn mouth(skin: &Skin) -> (f64, f64) {
    let m = &skin.manifest.mascot;
    if m.anchor == [i64::from(m.w / 2), i64::from(m.h)] {
        return hud::MOUTH;
    }
    (
        m.anchor[0] as f64 / f64::from(m.w.max(1)),
        m.anchor[1] as f64 / f64::from(m.h.max(1)),
    )
}

/// A w x h frame in the device's: scaled to fit and centred, as
/// (width, height, left, top).
fn fit(w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (dw, dh) = if w * H >= h * W {
        (W, ((h * W + w / 2) / w).max(1))
    } else {
        (((w * H + h / 2) / h).max(1), H)
    };
    (dw, dh, (W - dw) / 2, (H - dh) / 2)
}

/// `src`, sw x sh pixels of three channels, scaled to dw x dh by area
/// average: each pixel the mean of the source area it covers. In steps of
/// 1/dw and 1/dh of a source pixel every overlap is a whole number.
fn area(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dw * dh * 3);
    let whole = (sw * sh) as u64;
    for ty in 0..dh {
        let (y0, y1) = (ty * sh, (ty + 1) * sh);
        for tx in 0..dw {
            let (x0, x1) = (tx * sw, (tx + 1) * sw);
            let mut acc = [0u64; 3];
            for y in y0 / dh..y1.div_ceil(dh) {
                let wy = y1.min((y + 1) * dh) - y0.max(y * dh);
                for x in x0 / dw..x1.div_ceil(dw) {
                    let wt = (wy * (x1.min((x + 1) * dw) - x0.max(x * dw))) as u64;
                    for (a, &v) in acc.iter_mut().zip(&src[(y * sw + x) * 3..][..3]) {
                        *a += u64::from(v) * wt;
                    }
                }
            }
            out.extend(acc.map(|a| ((a + whole / 2) / whole) as u8));
        }
    }
    out
}

/// One frame as the device shows it, 320x256 BGR: its clip of the straight
/// RGBA sheet laid over the ground colour, then scaled and centred on it.
fn picture(sheet: &[u8], sheet_w: usize, clip: [u32; 4], ground: u32) -> Vec<u8> {
    let [x, y, w, h] = clip.map(|v| v as usize);
    let bg = [ground as u8, (ground >> 8) as u8, (ground >> 16) as u8];
    let mut own = Vec::with_capacity(w * h * 3);
    for row in y..y + h {
        for p in sheet[(row * sheet_w + x) * 4..][..w * 4].as_chunks::<4>().0 {
            let a = u32::from(p[3]);
            for (c, b) in [p[2], p[1], p[0]].into_iter().zip(bg) {
                own.push(((u32::from(c) * a + u32::from(b) * (255 - a) + 127) / 255) as u8);
            }
        }
    }
    let (dw, dh, dx, dy) = fit(w, h);
    let scaled = area(&own, w, h, dw, dh);
    let mut out = bg.repeat(W * H);
    for row in 0..dh {
        out[((dy + row) * W + dx) * 3..][..dw * 3]
            .copy_from_slice(&scaled[row * dw * 3..][..dw * 3]);
    }
    out
}

/// The device's frame darkened to black over its outer [FADE] pixels.
fn fade(bgr: &mut [u8]) {
    let near = |at: usize, of: usize| (at.min(of - 1 - at) + 1).min(FADE);
    for (i, p) in bgr.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let k = near(i % W, W) * near(i / W, H);
        for c in p {
            *c = (usize::from(*c) * k / (FADE * FADE)) as u8;
        }
    }
}

/// The file (spec 9.3): the head, the manifest, the frame table, the frames,
/// and the SHA-256 of all before it.
fn container(manifest: &[u8], frames: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    // only a very long name or version in skin.json gets it this big
    if manifest.len() > MAX_MANIFEST {
        return Err(format!(
            "The device pack's manifest would be {} bytes, over the device's limit of 16 KB. Shorten the name or version in skin.json.",
            manifest.len()
        ));
    }
    if let Some(f) = frames.iter().find(|f| f.len() > MAX_FRAME) {
        return Err(format!(
            "A frame is {} bytes, over the device's limit of 48 KB a frame.",
            f.len()
        ));
    }
    let mut at = 16 + manifest.len() + 8 * frames.len();
    let size = at + frames.iter().map(Vec::len).sum::<usize>() + 32;
    if size > MAX_FILE {
        return Err(format!(
            "The device pack would be {:.1} MB, over the limit of 6 MB.",
            size as f64 / (1024.0 * 1024.0)
        ));
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"CQSK");
    // version 1, flags 0
    out.extend_from_slice(&[1, 0, 0, 0]);
    out.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
    out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    out.extend_from_slice(manifest);
    for f in frames {
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&(f.len() as u32).to_le_bytes());
        at += f.len();
    }
    for f in frames {
        out.extend_from_slice(f);
    }
    let hash = sha256_hex(&out);
    out.extend(
        (0..32).map(|i| u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).expect("a hex digest")),
    );
    Ok(out)
}

#[cfg(windows)]
mod wic {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
        IWICImagingFactory, WICBitmapEncoderNoCache, WICJpegYCrCbSubsampling420,
    };
    use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, STREAM_SEEK_END, STREAM_SEEK_SET,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows::core::{PCWSTR, PWSTR, w};

    /// COM on this thread while this lives. A thread that already has it in
    /// the other model refuses; it works there as it is, and is left alone.
    struct Com(bool);

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances this thread's own CoInitializeEx
                unsafe { CoUninitialize() };
            }
        }
    }

    // the fields drop in this order: the factory before COM goes
    pub struct Wic {
        factory: IWICImagingFactory,
        _com: Com,
    }

    fn said(e: windows::core::Error) -> String {
        format!("Windows could not encode a JPEG: {e}.")
    }

    fn option(bag: &IPropertyBag2, name: PCWSTR, value: VARIANT) -> windows::core::Result<()> {
        let prop = PROPBAG2 {
            pstrName: PWSTR(name.0.cast_mut()),
            ..Default::default()
        };
        // SAFETY: one property and its one value, both alive through the call;
        // the bag only reads the name
        unsafe { bag.Write(1, &prop, &value) }
    }

    impl Wic {
        pub fn new() -> Result<Wic, String> {
            // SAFETY: plain COM start and creation; Com undoes the start
            unsafe {
                let com = Com(CoInitializeEx(None, COINIT_MULTITHREADED).is_ok());
                let factory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                        .map_err(said)?;
                Ok(Wic { factory, _com: com })
            }
        }

        /// `bgr`, w x h, as a baseline JPEG with 4:2:0 chroma.
        pub fn jpeg(&self, bgr: &[u8], w: u32, h: u32, quality: f32) -> Result<Vec<u8>, String> {
            self.encode(bgr, w, h, quality).map_err(said)
        }

        fn encode(
            &self,
            bgr: &[u8],
            w: u32,
            h: u32,
            quality: f32,
        ) -> windows::core::Result<Vec<u8>> {
            let fail = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
            // SAFETY: every object is this call's own; `bgr` is h rows of
            // w * 3 bytes (WritePixels checks its length against them)
            unsafe {
                let stream = SHCreateMemStream(None).ok_or_else(fail)?;
                let encoder = self
                    .factory
                    .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
                encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
                let (mut frame, mut options) = (None, None);
                encoder.CreateNewFrame(&mut frame, &mut options)?;
                let (frame, options) = (frame.ok_or_else(fail)?, options.ok_or_else(fail)?);
                option(&options, w!("ImageQuality"), VARIANT::from(quality))?;
                option(
                    &options,
                    w!("JpegYCrCbSubsampling"),
                    VARIANT::from(WICJpegYCrCbSubsampling420.0 as u8),
                )?;
                frame.Initialize(&options)?;
                frame.SetSize(w, h)?;
                let mut format = GUID_WICPixelFormat24bppBGR;
                frame.SetPixelFormat(&mut format)?;
                if format != GUID_WICPixelFormat24bppBGR {
                    return Err(fail());
                }
                frame.WritePixels(h, w * 3, bgr)?;
                frame.Commit()?;
                encoder.Commit()?;
                let mut len = 0u64;
                stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
                stream.Seek(0, STREAM_SEEK_SET, None)?;
                let mut out = vec![0u8; len as usize];
                let mut got = 0u32;
                stream
                    .Read(out.as_mut_ptr().cast(), len as u32, Some(&mut got))
                    .ok()?;
                if u64::from(got) != len {
                    return Err(fail());
                }
                Ok(out)
            }
        }
    }
}

#[cfg(not(windows))]
mod wic {
    pub struct Wic;

    impl Wic {
        pub fn new() -> Result<Wic, String> {
            Err("The device pack can be made on Windows only.".into())
        }

        pub fn jpeg(&self, _: &[u8], _: u32, _: u32, _: f32) -> Result<Vec<u8>, String> {
            Err("The device pack can be made on Windows only.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;
    #[cfg(windows)]
    use crate::skin::DEFAULT;
    use chatq_core::wire::b64url_decode;

    fn le32(b: &[u8], at: usize) -> usize {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    /// The manifest and the frames of a file whose bounds hold.
    fn parts(b: &[u8]) -> (&[u8], Vec<Vec<u8>>) {
        let (m, n) = (le32(b, 8), le32(b, 12));
        let frames = (0..n)
            .map(|i| {
                let e = 16 + m + 8 * i;
                b[le32(b, e)..][..le32(b, e + 4)].to_vec()
            })
            .collect();
        (&b[16..16 + m], frames)
    }

    /// The tests' own reader of a `.cqs`, as the device checks one (the hash
    /// is the transfer's to check): what is in it, or why it is refused.
    fn open(b: &[u8]) -> Result<Value, &'static str> {
        if b.len() < 48 || b.len() > MAX_FILE {
            return Err("size");
        }
        if &b[..4] != b"CQSK" {
            return Err("magic");
        }
        if b[4..6] != [1, 0] {
            return Err("version");
        }
        let (m, n, end) = (le32(b, 8), le32(b, 12), b.len() - 32);
        if 16 + m > end {
            return Err("manifest");
        }
        if n > (Mood::ALL.len() + 1) * skin::MAX_FRAMES as usize || 16 + m + 8 * n > end {
            return Err("count");
        }
        let j: Value = serde_json::from_slice(&b[16..16 + m]).map_err(|_| "manifest")?;
        let table = 16 + m + 8 * n;
        let mut frames = Vec::new();
        for i in 0..n {
            let e = 16 + m + 8 * i;
            let (at, size) = (le32(b, e), le32(b, e + 4));
            if size == 0 || size > MAX_FRAME || at < table || at + size > end {
                return Err("frame");
            }
            frames.push(json!({"at": at, "size": size}));
        }
        let mut moods = Map::new();
        for mood in Mood::ALL {
            let c = &j["moods"][mood.as_str()];
            if c.is_null() {
                continue;
            }
            let of = |k: &str| c[k].as_u64().ok_or("clip");
            let (first, count, fps) = (of("first")?, of("frames")?, of("fps")?);
            let play = c["play"].as_str().ok_or("clip")?;
            if count == 0
                || count > skin::MAX_FRAMES
                || fps == 0
                || first + count > n as u64
                || !["loop", "pingpong"].contains(&play)
            {
                return Err("clip");
            }
            moods.insert(mood.as_str().into(), c.clone());
        }
        let swap = &j["swap"];
        if !swap.is_null() {
            let of = |k: &str| swap[k].as_u64().ok_or("clip");
            let (first, count, fps) = (of("first")?, of("frames")?, of("fps")?);
            if count == 0 || count > skin::MAX_FRAMES || fps == 0 || first + count > n as u64 {
                return Err("clip");
            }
        }
        Ok(json!({
            "ok": true,
            "swap": swap,
            "id": j["id"],
            "src": j["src"],
            "box": j["colours"]["box"],
            "moods": moods,
            "frames": frames,
            "fallback": j["fallback"],
        }))
    }

    /// The device's face rule (spec 9.5), over the moods in its file.
    fn face(moods: &[&str], fallback: &Value, want: &str) -> Value {
        let has = |m: &str| moods.contains(&m);
        let other = fallback[want].as_str().filter(|m| has(m));
        json!(match (has(want), other) {
            (true, _) => Some(want),
            (false, Some(f)) => Some(f),
            _ => ["ready", "idle"].into_iter().find(|m| has(m)),
        })
    }

    #[test]
    fn the_device_pack_vectors_hold() {
        let mut seen = std::collections::BTreeSet::new();
        for c in testkit::load("device-pack") {
            let (i, name) = (&c.input, &c.name);
            let text = |k: &str| i[k].as_str().unwrap_or_else(|| panic!("{name}: {k}"));
            let bytes = || {
                let b64 = text("pack")
                    .trim_end_matches('=')
                    .replace('+', "-")
                    .replace('/', "_");
                b64url_decode(&b64).unwrap_or_else(|| panic!("{name}: base64"))
            };
            let got = match text("op") {
                "good" => {
                    let b = bytes();
                    // the writer makes these very bytes of the same parts
                    let (manifest, frames) = parts(&b);
                    assert_eq!(container(manifest, &frames).unwrap(), b, "{name}");
                    open(&b).unwrap_or_else(|why| panic!("{name}: refused, {why}"))
                }
                "bad" => match open(&bytes()) {
                    Ok(_) => json!({"ok": true}),
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "face" => {
                    let moods: Vec<&str> = i["moods"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_str)
                        .collect();
                    json!({"face": face(&moods, &i["fallback"], text("want"))})
                }
                "frame_at" => {
                    let play = match text("play") {
                        "pingpong" => Play::Pingpong,
                        _ => Play::Loop,
                    };
                    let frames = i["frames"].as_u64().unwrap() as u32;
                    json!({"frame": anim::frame_at(play, frames, i["step"].as_u64().unwrap())})
                }
                other => panic!("{name}: no such op {other}"),
            };
            assert_eq!(got, c.expect, "{name}");
            seen.insert(text("op").to_string());
        }
        assert_eq!(seen.len(), 4, "{seen:?}");
    }

    /// The first marker segment of a kind in a JPEG's header.
    fn segment(jpeg: &[u8], marker: u8) -> Option<&[u8]> {
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let mut at = 2;
        while at + 4 <= jpeg.len() && jpeg[at] == 0xFF && jpeg[at + 1] != 0xDA {
            let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
            if jpeg[at + 1] == marker {
                return Some(&jpeg[at + 4..at + 2 + len]);
            }
            at += 2 + len;
        }
        None
    }

    fn assert_baseline_420(jpeg: &[u8]) {
        let sof = segment(jpeg, 0xC0).expect("SOF0, baseline");
        // precision, height, width, three components of (id, h v, table)
        assert_eq!(sof[..6], [8, 1, 0, 1, 64, 3]);
        assert_eq!([sof[7], sof[10], sof[13]], [0x22, 0x11, 0x11], "4:2:0");
    }

    // a pack is encoded on Windows alone (wic)
    #[cfg(windows)]
    #[test]
    fn the_builtin_skin_converts() {
        let data = testkit::data_dir("pack-builtin");
        let began = std::time::Instant::now();
        let p = build(&data, DEFAULT).unwrap();
        let took = began.elapsed();
        println!(
            "default: {} frames, {} bytes, {took:?}",
            p.frames,
            p.bytes.len()
        );
        assert_eq!((p.id.as_str(), p.frames), ("default", 371));
        assert_eq!(p.moods(), Mood::ALL.map(Mood::as_str));
        assert_eq!(src_of(&data, DEFAULT).unwrap(), p.src);
        assert_eq!(p.src.len(), 16);
        let v = open(&p.bytes).unwrap();
        assert_eq!((&v["src"], &v["box"]), (&json!(p.src), &json!("#0B0B12")));
        assert_eq!(
            v["moods"]["ready"],
            json!({"first": 64, "frames": 56, "fps": 13, "play": "loop"})
        );
        assert_eq!(v["swap"], json!({"first": 353, "frames": 18, "fps": 30}));
        assert!(p.bytes.len() <= SMALL, "{}", p.bytes.len());
        let (manifest, frames) = parts(&p.bytes);
        assert_eq!(container(manifest, &frames).unwrap(), p.bytes);
        let m: Value = serde_json::from_slice(manifest).unwrap();
        assert_eq!(m["colours"]["text"], "#5EF6FF");
        assert_eq!(m["colours"]["name"], "#FF7067");
        assert_eq!(m["colours"]["primary"], "#F0B537");
        // anchor [80, 79] of a 160x128 mascot at 3, in its crop from 60, 48, at 8:9
        assert_eq!(m["mouth"], json!([160, 168]));
        assert_eq!((&m["maxChars"], &m["q"]), (&json!(95), &json!(72)));
        assert_baseline_420(&frames[0]);
    }

    /// A pack of 6x4 frames in the data folder: idle two frames, ready one.
    fn small_pack(data: &Path, id: &str, colours: Value, red: u8) {
        let dir = data.join("skins").join(id);
        std::fs::create_dir_all(dir.join("moods")).unwrap();
        let manifest = json!({
            "format": 1, "id": id, "name": "Small", "voice": "S",
            "mascot": {"w": 6, "h": 4, "scale": 1},
            "moods": ["idle", "ready"], "colours": colours,
        });
        std::fs::write(dir.join("skin.json"), manifest.to_string()).unwrap();
        for (mood, frames) in [("idle", 2u32), ("ready", 1)] {
            let meta = json!({"frames": frames, "fps": 2, "w": 6, "h": 4, "cols": frames});
            std::fs::write(dir.join(format!("moods/{mood}.json")), meta.to_string()).unwrap();
            let mut png = Vec::new();
            let mut enc = png::Encoder::new(&mut png, 6 * frames, 4);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[red, 0, 0, 255].repeat((24 * frames) as usize))
                .unwrap();
            std::fs::write(dir.join(format!("moods/{mood}.png")), png).unwrap();
        }
    }

    // a pack is encoded on Windows alone (wic)
    #[cfg(windows)]
    #[test]
    fn a_pack_of_the_data_folder_and_what_its_src_follows() {
        let data = testkit::data_dir("pack-own");
        small_pack(&data, "small", json!({}), 200);
        let p = build(&data, "small").unwrap();
        assert_eq!(p.frames, 3);
        assert_eq!(p.moods(), ["idle", "ready"]);
        let (manifest, frames) = parts(&p.bytes);
        let m: Value = serde_json::from_slice(manifest).unwrap();
        // none of its own: the built-in's box, and the default anchor's
        // mouth on a 320x213 picture 21 rows down
        assert_eq!(m["colours"]["box"], "#0B0B12");
        assert_eq!(m["mouth"], json!([102, 162]));
        assert_baseline_420(&frames[0]);

        small_pack(&data, "small", json!({"box": "#102030"}), 200);
        let boxed = src_of(&data, "small").unwrap();
        assert_ne!(boxed, p.src);
        small_pack(&data, "small", json!({"box": "#102030"}), 201);
        assert_ne!(src_of(&data, "small").unwrap(), boxed);
    }

    // a pack is encoded on Windows alone (wic)
    #[cfg(windows)]
    #[test]
    fn a_swap_atlas_goes_along_as_a_clip_of_its_own() {
        let data = testkit::data_dir("pack-swap");
        small_pack(&data, "small", json!({}), 200);
        let plain = build(&data, "small").unwrap();
        assert!(open(&plain.bytes).unwrap()["swap"].is_null());

        // idle's atlas again, as the swap: two frames after the moods' three
        let moods = data.join("skins/small/moods");
        let copy = |ext: &str| {
            std::fs::copy(
                moods.join(format!("idle.{ext}")),
                moods.join(format!("swap.{ext}")),
            )
            .unwrap()
        };
        copy("json");
        copy("png");
        let p = build(&data, "small").unwrap();
        assert_eq!((p.frames, p.moods().len()), (5, 2));
        assert_ne!(p.src, plain.src);
        assert_eq!(src_of(&data, "small").unwrap(), p.src);
        let v = open(&p.bytes).unwrap();
        assert_eq!(v["swap"], json!({"first": 3, "frames": 2, "fps": 2}));

        // half of one is no swap, and the pack is the plain one again
        std::fs::remove_file(moods.join("swap.json")).unwrap();
        assert_eq!(build(&data, "small").unwrap(), plain);
    }

    // a pack is encoded on Windows alone (wic)
    #[cfg(windows)]
    #[test]
    fn a_packs_own_device_file_goes_as_it_is() {
        let data = testkit::data_dir("pack-ready");
        small_pack(&data, "small", json!({}), 90);
        let other = build(&data, "small").unwrap();
        small_pack(&data, "small", json!({}), 200);
        let plain = build(&data, "small").unwrap();
        assert_ne!(other.src, plain.src);

        let ready = data.join("skins/small").join(READY);
        std::fs::write(&ready, &other.bytes).unwrap();
        assert_eq!(build(&data, "small").unwrap(), other);
        assert_eq!(src_of(&data, "small").unwrap(), other.src);
        // the PC's own skin has no word of it
        assert!(skin::load(&data, "small").unwrap().notes.is_empty());

        // cut short, one byte off, another pack's: converted as before
        let mut off = other.bytes.clone();
        off[200] ^= 1;
        small_pack(&data, "twin", json!({}), 90);
        let twin = build(&data, "twin").unwrap().bytes;
        for bad in [&other.bytes[..other.bytes.len() - 1], &off, &twin, b""] {
            std::fs::write(&ready, bad).unwrap();
            assert_eq!(build(&data, "small").unwrap(), plain);
            assert_eq!(src_of(&data, "small").unwrap(), plain.src);
        }

        // and of an earlier version of the pack
        std::fs::write(&ready, &other.bytes).unwrap();
        let json = data.join("skins/small/skin.json");
        let mut v: Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
        v["version"] = json!("2.0.0");
        std::fs::write(&json, v.to_string()).unwrap();
        assert_ne!(build(&data, "small").unwrap().src, other.src);
    }

    #[test]
    fn a_crop_fades_at_its_edges_alone() {
        let mut p = vec![196u8; W * H * 3];
        fade(&mut p);
        let at = |x: usize, y: usize| p[(y * W + x) * 3];
        assert_eq!((at(0, 0), at(0, 128), at(W - 1, 128)), (1, 14, 14));
        assert_eq!((at(160, 0), at(160, H - 1)), (14, 14));
        assert_eq!(
            (at(13, 13), at(W - 14, H - 14), at(160, 128)),
            (196, 196, 196)
        );
    }

    // a pack is encoded on Windows alone (wic)
    #[cfg(windows)]
    #[test]
    fn a_device_crop_is_what_the_device_shows() {
        let data = testkit::data_dir("pack-crop");
        small_pack(&data, "small", json!({}), 200);
        let whole = build(&data, "small").unwrap();
        let path = data.join("skins/small/skin.json");
        let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut with = |crop: Value| {
            v["device"] = json!({ "crop": crop });
            std::fs::write(&path, v.to_string()).unwrap();
            build(&data, "small")
        };
        // the default mouth, 32 % and 66 % of 6x4, in the 4x3 from 1, 1 that
        // is drawn 320x240, 8 rows down
        let p = with(json!([1, 1, 4, 3])).unwrap();
        assert_ne!(p.src, whole.src);
        let m: Value = serde_json::from_slice(parts(&p.bytes).0).unwrap();
        assert_eq!(m["mouth"], json!([74, 139]));
        for (crop, why) in [
            (json!([3, 0, 4, 3]), "inside the 6x4 frame"),
            (json!([0, 0, 0, 3]), "w and h above 0"),
            (json!([0, 0, 4]), "w and h above 0"),
        ] {
            let said = with(crop).unwrap_err();
            assert!(said.contains("device.crop") && said.contains(why), "{said}");
        }
    }

    #[test]
    fn what_is_refused_says_why() {
        let data = testkit::data_dir("pack-refused");
        let said = build(&data, "nope").unwrap_err();
        assert!(
            said.contains("nope") && said.contains("not found"),
            "{said}"
        );
        assert!(src_of(&data, "nope").is_err());
        let long = "a".repeat(33);
        small_pack(&data, &long, json!({}), 1);
        assert!(build(&data, &long).unwrap_err().contains("32 characters"));
    }

    #[test]
    fn the_pack_limits() {
        let frame = vec![0u8; MAX_FRAME];
        assert!(container(b"{}", std::slice::from_ref(&frame)).is_ok());
        let said = container(b"{}", &[vec![0; MAX_FRAME + 1]]).unwrap_err();
        assert!(said.contains("48 KB"), "{said}");
        let said = container(b"{}", &vec![frame; 128]).unwrap_err();
        assert!(said.contains("6 MB"), "{said}");
        assert!(container(&[b' '; MAX_MANIFEST], &[]).is_ok());
        let said = container(&[b' '; MAX_MANIFEST + 1], &[]).unwrap_err();
        assert!(said.contains("16 KB"), "{said}");
    }

    #[test]
    fn a_frame_is_laid_over_the_ground_then_scaled_and_centred() {
        assert_eq!(fit(320, 256), (320, 256, 0, 0));
        assert_eq!(fit(480, 384), (320, 256, 0, 0));
        assert_eq!(fit(100, 100), (256, 256, 32, 0));
        assert_eq!(fit(640, 256), (320, 128, 0, 64));
        // 3 across into 2: a whole pixel and half of the middle one each
        assert_eq!(
            area(&[0, 0, 0, 90, 90, 90, 240, 240, 240], 3, 1, 2, 1),
            [30, 30, 30, 190, 190, 190]
        );
        // a sheet of two 2x1 frames; the second is half-clear red and clear
        let sheet = [[9, 9, 9, 255]; 2]
            .into_iter()
            .chain([[255, 0, 0, 128], [0, 255, 0, 0]])
            .flatten()
            .collect::<Vec<u8>>();
        let out = picture(&sheet, 4, [2, 0, 2, 1], 0x10_2030);
        let at = |x: usize, y: usize| out[(y * W + x) * 3..][..3].to_vec();
        // 320x160, 48 rows of ground above and below
        assert_eq!(at(0, 47), [0x30, 0x20, 0x10]);
        assert_eq!(at(0, 48), [24, 16, 136], "BGR, over the ground");
        assert_eq!(at(319, 207), [0x30, 0x20, 0x10]);
        assert_eq!(at(0, 208), [0x30, 0x20, 0x10]);
    }
}
