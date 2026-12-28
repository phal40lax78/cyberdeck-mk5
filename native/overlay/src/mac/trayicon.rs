// The Mac twin of trayicon/win.rs (trayicon.rs, whose `sys` this is): a
// menu bar status item through tray-icon and the hotkeys through
// global-hotkey. What differs on a Mac: a balloon is a notification posted
// by osascript, with no click to come back (that needs a signed bundle) and
// no icon of its own; nothing like Explorer's restart drops the item, so
// readd has nothing to do; and F21 to F24 have no key code, so those are
// refused as if taken.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, Once};
use std::time::Duration;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2::MainThreadMarker;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Art, Ev, brand, global_key, picture};
use crate::{model, selflog};

/// The picture's side and its canvas's, in pixels. tray-icon shows a picture
/// at its pixel size in points, cut down to 22: a 44 px canvas is therefore
/// 22 points, sharp on a 2x screen, and the 36 px picture in it 18 points.
const PICTURE: usize = 36;
const CANVAS: usize = 44;

/// The id each of our hotkeys (1 to 7) has in global-hotkey's events: the
/// handler is one for the process and Send, so not the Tray's own.
static IDS: Mutex<[Option<u32>; 8]> = Mutex::new([None; 8]);

/// `ev` to App::tray on the UI thread, after whatever is running now: a
/// handler comes from inside AppKit or Carbon.
fn push(ev: Ev) {
    let _ = slint::invoke_from_event_loop(move || crate::app::with_app(move |a| a.tray(ev)));
}

/// Both crates keep one handler for the process, set once.
fn wire() {
    static WIRE: Once = Once::new();
    WIRE.call_once(|| {
        TrayIconEvent::set_event_handler(Some(|e| {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                match button {
                    MouseButton::Left => push(Ev::Left),
                    MouseButton::Right => push(Ev::Right),
                    _ => {}
                }
            }
        }));
        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
            if e.state != HotKeyState::Pressed {
                return;
            }
            let at = IDS
                .lock()
                .ok()
                .and_then(|ids| ids.iter().position(|id| *id == Some(e.id)));
            if let Some(i) = at {
                push(Ev::Hotkey(i as i32 + 1));
            }
        }));
    });
}

/// trayicon's picture as tray-icon takes it: RGBA, not picture's BGRA, in
/// the middle of its canvas.
fn image(dot: u32, ring: u32, art: Option<&Art>) -> Option<Icon> {
    let bgra = picture(PICTURE, dot, ring, art);
    let pad = (CANVAS - PICTURE) / 2;
    let mut rgba = vec![0u8; CANVAS * CANVAS * 4];
    for (y, row) in bgra.as_chunks::<{ PICTURE * 4 }>().0.iter().enumerate() {
        let at = ((y + pad) * CANVAS + pad) * 4;
        let to = rgba[at..at + PICTURE * 4].as_chunks_mut::<4>().0;
        for (to, p) in to.iter_mut().zip(row.as_chunks::<4>().0) {
            *to = [p[2], p[1], p[0], p[3]];
        }
    }
    Icon::from_rgba(rgba, CANVAS as u32, CANVAS as u32).ok()
}

/// The status item in the menu bar, and the hotkeys.
pub struct Tray {
    /// None if the system gives no hotkey handler: every register fails
    manager: Option<GlobalHotKeyManager>,
    icon: Option<TrayIcon>,
    /// the skin's still under the dot (set_art); None, the dot alone
    art: Option<Art>,
    key: String,
    tip: String,
    told: bool,
    keys: [Option<HotKey>; 8],
}

impl Tray {
    /// The item comes with the first set. None off the main thread, where
    /// neither crate works - but in a test, which is never on it, a tray
    /// with no hotkeys and no item, for what the app does when it has one.
    pub fn new() -> Option<Tray> {
        let manager = if MainThreadMarker::new().is_some() {
            wire();
            GlobalHotKeyManager::new()
                .map_err(|e| selflog::line(&format!("tray: no hotkeys: {e}")))
                .ok()
        } else if cfg!(test) {
            None
        } else {
            return None;
        };
        Some(Tray {
            manager,
            icon: None,
            art: None,
            key: String::new(),
            tip: "Mk.5".into(),
            told: false,
            keys: [None; 8],
        })
    }

    /// The icon in `dot` (ARGB) ringed in `ring` (RGB), and its tooltip:
    /// each sent only when it changed; an item not yet in the menu bar is
    /// added (again, after a failed add). Not a template image, which would
    /// lose the dot's colour.
    pub fn set(&mut self, dot: u32, ring: u32, tip: &str) {
        let key = format!("{dot:08x}|{ring:06x}");
        let icon_new = key != self.key;
        let tip_new = tip != self.tip;
        if tip_new {
            self.tip = tip.into();
        }
        if let Some(item) = &self.icon {
            if icon_new
                && let Some(icon) = image(dot, ring, self.art.as_ref())
                && item.set_icon(Some(icon)).is_ok()
            {
                self.key = key;
            }
            if tip_new {
                let _ = item.set_tooltip(Some(brand(&self.tip)));
            }
            return;
        }
        let Some(icon) = image(dot, ring, self.art.as_ref()) else {
            return;
        };
        // no menu: the overlay draws its own (App::open_menu)
        let built = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(brand(&self.tip))
            .with_menu_on_left_click(false)
            .build();
        match built {
            Ok(item) => {
                self.icon = Some(item);
                self.key = key;
            }
            Err(e) => {
                if !self.told {
                    selflog::line(&format!(
                        "tray: the icon was not added - tried again each second: {e}"
                    ));
                }
                self.told = true;
            }
        }
    }

    /// Another skin's still under the dot: drawn at the next set, whose
    /// colours then count as new.
    pub fn set_art(&mut self, art: Option<Art>) {
        self.art = art;
        self.key.clear();
    }

    /// Windows' Explorer restart only: a status item stays.
    pub fn readd(&mut self) {}

    /// A notification, `title` over `text`, and Ev::BalloonGone after `ms`
    /// so App's state moves on; the system decides how long it shows, and
    /// there is no `icon` to choose. False with no icon up, as on Windows, or
    /// if osascript does not start.
    pub fn balloon(&mut self, title: &str, text: &str, _icon: &str, ms: u32) -> bool {
        if self.icon.is_none() {
            return false;
        }
        // the texts are argv, never part of the script: a chat's title
        // could otherwise run as AppleScript
        let child = Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv"])
            .args([
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
            ])
            .args(["-e", "end run", "--"])
            .arg(brand(title).as_ref())
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                selflog::line(&format!("tray: no notification: {e}"));
                return false;
            }
        };
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        // only the newest one's end counts: an older one's would clear what
        // a click on the newer stands for
        static LAST: AtomicU32 = AtomicU32::new(0);
        let mine = LAST.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        slint::Timer::single_shot(Duration::from_millis(ms.max(1000).into()), move || {
            if LAST.load(Ordering::Relaxed) == mine {
                push(Ev::BalloonGone);
            }
        });
        true
    }

    /// `k` under `id` (MAIN, CONSOLE, DISGUISE, NEXT or a card key's): false when
    /// the system refuses it, another program holding those keys.
    pub fn register(&mut self, id: i32, k: &model::Hotkey) -> bool {
        self.unregister(id);
        let i = (id - 1) as usize;
        let (Some(manager), Some(key)) = (&self.manager, global_key(k)) else {
            return false;
        };
        if manager.register(key).is_err() {
            return false;
        }
        self.keys[i] = Some(key);
        if let Ok(mut ids) = IDS.lock() {
            ids[i] = Some(key.id());
        }
        true
    }

    pub fn unregister(&mut self, id: i32) {
        let i = (id - 1) as usize;
        let Some(key) = self.keys[i].take() else {
            return;
        };
        if let Some(manager) = &self.manager {
            let _ = manager.unregister(key);
        }
        if let Ok(mut ids) = IDS.lock() {
            ids[i] = None;
        }
    }

    pub fn held(&self, id: i32) -> bool {
        self.keys[(id - 1) as usize].is_some()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        for id in 1..=self.keys.len() as i32 {
            self.unregister(id);
        }
    }
}
