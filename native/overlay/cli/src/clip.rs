//! What -Paste finds on the clipboard, read only (the queue's paste rules):
//! the files copied, else a picture as the bytes of a .png, and the text where
//! there is neither. Windows reads its clipboard, a Mac its general
//! pasteboard.
//!
//! Under the test variable the real one is never opened: CHATQ_CLI_CLIPBOARD
//! names a JSON file standing for it, {"files": [paths], "text": "...",
//! "png": <a .png file>, "bmp": <a .bmp file>}, and with none the clipboard
//! cannot be read.

use crate::req;
use chatq_overlay_collect::dib::dib_to_png;
use serde_json::Value;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Clip {
    pub files: Vec<String>,
    /// a .png file's bytes
    pub image: Option<Vec<u8>>,
    pub text: Option<String>,
}

/// None where the clipboard cannot be read.
pub fn read() -> Option<Clip> {
    if req::test_root().is_some() {
        let file = std::env::var("CHATQ_CLI_CLIPBOARD").ok()?;
        return from_seam(&std::fs::read_to_string(file).ok()?);
    }
    system()
}

fn from_seam(json: &str) -> Option<Clip> {
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let files = v["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let image = match (v["png"].as_str(), v["bmp"].as_str()) {
        (Some(png), _) => Some(std::fs::read(png).ok()?),
        // a .bmp file is a DIB with a 14-byte file header in front
        (None, Some(bmp)) => Some(dib_to_png(std::fs::read(bmp).ok()?.get(14..)?).ok()?),
        _ => None,
    };
    let mut clip = Clip {
        files,
        image,
        text: None,
    };
    if clip.files.is_empty() && clip.image.is_none() {
        clip.text = v["text"].as_str().map(str::to_string);
    }
    Some(clip)
}

#[cfg(windows)]
fn system() -> Option<Clip> {
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};
    // another program may hold it for a moment
    for _ in 0..10 {
        // SAFETY: no owner window; closed below whatever the read does
        if unsafe { OpenClipboard(None) }.is_ok() {
            let got = win::read_open();
            // SAFETY: opened just above
            let _ = unsafe { CloseClipboard() };
            return got;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

#[cfg(windows)]
mod win {
    use super::{Clip, dib_to_png};
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        GetClipboardData, IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::core::w;

    fn data(format: u32) -> Option<HANDLE> {
        // SAFETY: the clipboard is open (the caller's), and the handle stays
        // its own
        unsafe {
            IsClipboardFormatAvailable(format).ok()?;
            GetClipboardData(format).ok()
        }
    }

    /// A clipboard handle's bytes, copied out while it is locked.
    fn bytes(h: HANDLE) -> Option<Vec<u8>> {
        let g = HGLOBAL(h.0);
        // SAFETY: a global memory handle of the open clipboard, read within
        // the size it gives and unlocked after
        unsafe {
            let p = GlobalLock(g) as *const u8;
            if p.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
            let _ = GlobalUnlock(g);
            Some(all)
        }
    }

    fn files() -> Vec<String> {
        let Some(h) = data(u32::from(CF_HDROP.0)) else {
            return Vec::new();
        };
        let drop = HDROP(h.0);
        // SAFETY: a CF_HDROP handle of the open clipboard; each name is read
        // into a buffer of the length it gives
        unsafe {
            let n = DragQueryFileW(drop, u32::MAX, None);
            (0..n)
                .map(|i| {
                    let len = DragQueryFileW(drop, i, None) as usize;
                    let mut buf = vec![0u16; len + 1];
                    DragQueryFileW(drop, i, Some(&mut buf));
                    String::from_utf16_lossy(&buf[..len])
                })
                .collect()
        }
    }

    /// A "PNG" entry first, which keeps transparency and the exact bytes,
    /// then the plain bitmap; None where one is there and does not read,
    /// rather than take another thing for it.
    pub fn read_open() -> Option<Clip> {
        let mut clip = Clip {
            files: files(),
            ..Clip::default()
        };
        // SAFETY: a constant name
        let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        if png != 0
            && let Some(h) = data(png)
        {
            clip.image = Some(bytes(h)?);
        } else if let Some(h) = data(u32::from(CF_DIB.0)).or_else(|| data(u32::from(CF_DIBV5.0))) {
            clip.image = Some(dib_to_png(&bytes(h)?).ok()?);
        }
        if clip.files.is_empty()
            && clip.image.is_none()
            && let Some(h) = data(u32::from(CF_UNICODETEXT.0))
        {
            let raw = bytes(h)?;
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|u| *u != 0)
                .collect();
            // a lone surrogate would become U+FFFD in a prompt: not read
            clip.text = Some(String::from_utf16(&units).ok()?);
        }
        Some(clip)
    }
}

#[cfg(target_os = "macos")]
fn system() -> Option<Clip> {
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypeFileURL,
        NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardTypeTIFF,
    };
    use objc2_foundation::{NSDictionary, NSURL};

    let board = NSPasteboard::generalPasteboard();
    let mut clip = Clip::default();
    // Finder names each file by a URL, sometimes one by number: filePathURL
    // makes a path of either
    if let Some(items) = board.pasteboardItems() {
        for item in items.iter() {
            // SAFETY: AppKit's constant, set before any of our code runs.
            let url = item.stringForType(unsafe { NSPasteboardTypeFileURL });
            let path = url
                .and_then(|s| NSURL::URLWithString(&s))
                .and_then(|u| u.filePathURL())
                .and_then(|u| u.path());
            if let Some(p) = path {
                clip.files.push(p.to_string());
            }
        }
    }
    // SAFETY: AppKit's constants, set before any of our code runs.
    let (text, png, tiff) = unsafe {
        (
            NSPasteboardTypeString,
            NSPasteboardTypePNG,
            NSPasteboardTypeTIFF,
        )
    };
    if let Some(d) = board.dataForType(png) {
        clip.image = Some(d.to_vec());
    } else if clip.files.is_empty()
        && let Some(d) = board.dataForType(tiff)
    {
        let rep = NSBitmapImageRep::imageRepWithData(&d)?;
        // SAFETY: no properties, so none of a wrong type.
        let made = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        };
        clip.image = Some(made?.to_vec());
    }
    if clip.files.is_empty() && clip.image.is_none() {
        clip.text = board.stringForType(text).map(|s| s.to_string());
    }
    Some(clip)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system() -> Option<Clip> {
    None
}
