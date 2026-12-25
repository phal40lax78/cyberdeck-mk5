// The panel's tray icon, its balloons and its hotkeys (A10), and what its
// menu holds, as the WPF overlay's NotifyIcon had them
// (New-ChatOverlayTrayIcon (removed in 0.12.0), Set-ChatOverlayTrayColor,
// Update-ChatOverlayMenu, Register-ChatOverlayHotkey): the icon, the
// balloons and the hotkeys on one hidden window of this thread's own, in
// raw Win32 - Shell_NotifyIcon, RegisterHotKey. Not tray-icon and muda, as
// the spike's --tray has them: a balloon's click comes back only to the
// icon's own window. A top-level window, hidden, not a message-only one:
// only top-level windows hear TaskbarCreated, the broadcast an Explorer
// restart sends, after which the icon is added again. The menu's items are
// menu_spec's, and row_menu's for a row swiped open; the overlay draws the
// menu itself (menu.rs, app/popup.rs), the icon's right click opening it at
// the pointer as the gear does. That half is trayicon/win.rs; on a Mac
// mac/trayicon.rs stands for it, and what is here is both systems'.
//
// What the window hears goes to a queue, drained by a message posted to
// it, so nothing of app.rs runs inside Shell_NotifyIcon's own calls. App's
// state is borrowed per event.
//
// The icon's picture is the skin's still (still_of: the pack's
// stills/tray.png, else its `tray` crop of a frame; the built-in's is the
// shard) with the state's dot at its bottom right; the WPF icon takes
// the same still (Get-ChatIconBitmap) under the same dot.

use serde_json::Value;

use crate::skin::{self, Mood, Skin};
use crate::{anim, clock, model, selflog};

// The icon, its balloons and its hotkeys, per system: raw Win32, or the
// Mac twin's status item.
#[cfg_attr(windows, path = "trayicon/win.rs")]
#[cfg_attr(not(windows), path = "mac/trayicon.rs")]
mod sys;
pub use sys::Tray;

/// What the icon's window heard, for app.rs (App::tray).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    Left,
    Right,
    BalloonClick,
    BalloonGone,
    Hotkey(i32),
    /// Explorer started again: the icon is gone from its tray
    // never sent on a Mac, which has no Explorer to start again
    #[cfg_attr(not(windows), allow(dead_code))]
    Readd,
}

/// One menu item; an empty name is a separator, and one with `sub` a
/// submenu's head, which is never picked. The verb is what a pick does,
/// fixed as the menu opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub name: &'static str,
    pub text: String,
    pub tip: String,
    pub verb: String,
    pub checked: bool,
    /// one of a group, one always on: checked shows a dot, not a tick
    pub radio: bool,
    pub grayed: bool,
    pub bold: bool,
    pub sub: Vec<Item>,
}

/// The hotkeys' ids: the panel's, the console's and the views' switch.
pub const MAIN: i32 = 1;
pub const CONSOLE: i32 = 2;
pub const DISGUISE: i32 = 3;
/// nextHotkey's: the next chat that needs you (app/next.rs). After the
/// card keys, as Tray::keys is indexed by id.
pub const NEXT: i32 = 8;
/// Character view's card keys, held only while the pointer is on the card
/// (App::card_shortcuts): F, R, Z and X, as the game's
pub const CARD_KEYS: [(i32, u32); 4] = [(4, 0x46), (5, 0x52), (6, 0x5A), (7, 0x58)];

/// What the menu is built from: Update-ChatOverlayMenu's state, and the
/// ask (the snapshot's header.ask) while one is out.
pub struct MenuIn<'a> {
    /// opened from the tray icon, not on the overlay itself
    pub tray: bool,
    /// the queue's column is up beside the panel
    pub queue_up: bool,
    pub ask: Option<&'a Value>,
    /// a scene on (App::cue): End demo is offered
    pub scene_on: bool,
    pub version: &'a str,
    pub hotkey_text: &'a str,
    pub hotkey_held: bool,
    /// nextHotkey's words, and whether that chord is held
    pub next_text: &'a str,
    pub next_held: bool,
    /// the Skin menu's packs, as skin::scan lists them, and the id of the
    /// skin on show
    pub skins: &'a [skin::Pack],
    pub skin_on: &'a str,
    /// Panel view (the disguise on): the tile panel alone, the built-in
    /// worn
    pub disguised: bool,
    /// the snapshot's header.snoozed: `{sessionId, title, until}`, the soonest
    /// first
    pub snoozed: &'a [&'a Value],
    /// now, epoch ms: the day a snoozed chat wakes on is told against it
    pub now_ms: i64,
}

fn item(name: &'static str, text: &str, tip: &str, verb: &str) -> Item {
    Item {
        name,
        text: text.into(),
        tip: tip.into(),
        verb: verb.into(),
        ..Default::default()
    }
}

fn separator() -> Item {
    Item::default()
}

/// The one menu of both views - the tray icon's, and a right click on the
/// panel, its bar or the HUD's character, and a click on the bar's gear.
/// The ask first, while one is out (its keys in its verbs: a pick answers
/// for the chats the menu showed); then opening things (the Snoozed chats'
/// submenu among them, while any is snoozed), the looks, the Settings
/// window, the menu's own, and quitting.
pub fn menu_spec(m: &MenuIn) -> Vec<Item> {
    menu_of(m, crate::app::PANEL_ONLY)
}

/// `menu_spec` for a build with or without the views (app::PANEL_ONLY),
/// which a test cannot switch.
fn menu_of(m: &MenuIn, panel_only: bool) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(ask) = m.ask.filter(|a| model::n(a, "count") > 0) {
        let n = model::n(ask, "count");
        let keys: Vec<String> = model::list(ask, "keys")
            .iter()
            .filter_map(|k| k.as_str().map(String::from))
            .collect();
        let keys = keys.join(",");
        let titles: Vec<String> = model::list(ask, "titles")
            .iter()
            .filter_map(|t| t.as_str().map(String::from))
            .collect();
        let s = if n != 1 { "s" } else { "" };
        items.push(item(
            "ask-go",
            &format!("Continue {n} cut-off chat{s}"),
            &titles.join("\n"),
            &format!("ask-go {keys}"),
        ));
        items.push(item(
            "ask-leave",
            "Leave them",
            model::ask_leave_tip(ask),
            &format!("ask-leave {keys}"),
        ));
        items.push(separator());
    }
    // the tray's alone: on the overlay the bar's queue button is beside it
    if m.tray {
        let (text, tip, verb) = if m.queue_up {
            (
                "Close queue",
                "The column beside the panel goes, the panel stays",
                "queue off",
            )
        } else {
            (
                "Open queue",
                "A column beside the panel - the waiting messages, a new one, Continue all",
                "queue on",
            )
        };
        items.push(Item {
            bold: true,
            ..item("console", text, tip, verb)
        });
    }
    // the chord only while it is ours: a taken one would not do this
    let next = if m.next_held {
        format!("Next chat that needs you\t{}", m.next_text)
    } else {
        "Next chat that needs you".into()
    };
    items.push(item(
        "next",
        &next,
        "Open the chat that has waited longest, then the next at each pick",
        "next",
    ));
    if !m.snoozed.is_empty() {
        items.push(snoozed_menu(m.snoozed, m.now_ms, &clock::local_wall));
    }
    items.push(separator());
    // the two views, the one on show dotted, for any skin, the built-in's
    // included: Panel view the plain look while someone else can see the
    // screen (the disguise on); the chord, which switches between them,
    // in each one's accelerator column; neither in a panel-only build
    // (app::PANEL_ONLY)
    let key = crate::app::DISGUISE_KEY;
    if !panel_only {
        items.push(Item {
            checked: m.disguised,
            radio: true,
            ..item(
                "panel-view",
                &format!("Panel view\t{key}"),
                "The tile panel alone, no character, in the built-in skin's words",
                "disguise on",
            )
        });
        items.push(Item {
            checked: !m.disguised,
            radio: true,
            ..item(
                "character-view",
                &format!("Character view\t{key}"),
                "The HUD around the picked skin's character",
                "disguise off",
            )
        });
    }
    // the skin's quick pick, and a scene's end while one runs (the director
    // and docs/overlay-demo.md end it here); neither in a panel-only build
    if !panel_only {
        items.push(skin_menu(m));
        if m.scene_on {
            items.push(item(
                "demo",
                "End demo",
                "Stop the scene on this overlay and give the skin its lines back; its console's director stops too",
                "end",
            ));
        }
    }
    // everything else the settings hold is the window's (settings/launch.rs)
    items.push(item(
        "settings",
        "Settings...",
        if panel_only {
            "The theme, the panel, phone alerts and maintenance - in a window of its own"
        } else {
            "The theme, the panel, the skin, phone alerts and maintenance - in a window of its own"
        },
        "settings",
    ));
    items.push(separator());
    let name = if panel_only {
        "Chat Manager"
    } else {
        "Cyberdeck Mk.5"
    };
    items.push(Item {
        grayed: true,
        ..item("version", &format!("{name} {}", m.version), "", "")
    });
    let t = m.hotkey_text;
    let hotkey = if m.hotkey_held {
        format!("hotkey  {t}")
    } else if !t.is_empty() && !model::eq(t, "none") {
        format!("hotkey  {t} (taken)")
    } else {
        "no hotkey".into()
    };
    items.push(Item {
        grayed: true,
        ..item("hotkey", &hotkey, "", "")
    });
    // the only way out but chatoverlay -Stop: the bar's × minimizes to the tray
    items.push(separator());
    items.push(item(
        "exit",
        "Exit",
        "Close the overlay - it stays closed until you next sign in, or until chatoverlay starts it",
        "close",
    ));
    items
}

/// The Snoozed submenu, while a chat is snoozed: each chat by its title and
/// when it wakes, a pick sending `unsnooze s:<sessionId>`.
fn snoozed_menu(snoozed: &[&Value], now_ms: i64, wall: clock::Wall) -> Item {
    let sub = snoozed
        .iter()
        .map(|c| {
            let text = format!(
                "{} - {}",
                model::format_title(&model::s(c, "title"), 40),
                snoozed_until(model::n(c, "until"), now_ms, wall)
            );
            item(
                "unsnooze",
                &text,
                "Back on the list now",
                &format!("unsnooze s:{}", model::s(c, "sessionId")),
            )
        })
        .collect();
    Item {
        sub,
        ..item("snoozed", &format!("Snoozed ({})", snoozed.len()), "", "")
    }
}

/// When a snoozed chat wakes, local: `until 14:05`, or `until tomorrow
/// 08:00` for a later day than `now_ms`'s, both told by `wall`.
fn snoozed_until(until_ms: i64, now_ms: i64, wall: clock::Wall) -> String {
    let (t, now) = (wall(until_ms), wall(now_ms));
    let day = if t.date() > now.date() {
        "tomorrow "
    } else {
        ""
    };
    format!("until {day}{}", t.format("%H:%M"))
}

/// The menu of an open row of the tile panel, under its grey block (App::open_row_menu):
/// Mark read or unread, Snooze with its three lengths, Open, and Archive.
/// Each verb names the row by its key, fixed as the menu opens. What the row
/// cannot take is greyed, with no verb and no submenu, and its tip says why.
/// A VS Code task's has its own: Show it, a held queue's two answers, Mark
/// read on one that ended, and Queue a task...
pub fn row_menu(row: &Value) -> Vec<Item> {
    let key = model::s(row, "key");
    if model::row_task(row) {
        let mut items = vec![item(
            "task-show",
            "Show in VS Code",
            model::TASK_SHOW_TIP,
            &format!("show {key}"),
        )];
        if model::task_held(row) {
            for (name, text, tip, act) in [
                ("task-go", "Go on", model::TASK_GO_TIP, "go"),
                (
                    "task-clear",
                    "Clear the queue",
                    model::TASK_CLEAR_TIP,
                    "clear",
                ),
            ] {
                items.push(item(name, text, tip, &format!("{act} {key}")));
            }
        }
        if model::task_ended(row) {
            let verb = format!("read {key}");
            items.push(item("task-read", "Mark read", model::TASK_READ_TIP, &verb));
        }
        items.push(queue_item(&key));
        return items;
    }
    let kind = model::s(row, "kind");
    let job = model::eq(&kind, "job");
    let has_sid = !model::s(row, "sessionId").is_empty();
    let off = |it: Item, why: &str| Item {
        grayed: true,
        tip: why.into(),
        verb: String::new(),
        sub: Vec::new(),
        ..it
    };
    let mut items = Vec::new();

    // the host keeps unread dots for chats a process holds or a tab has open
    let unread = model::t(row, "unread");
    let (text, verb) = if unread {
        ("Mark read", format!("read {key}"))
    } else {
        ("Mark unread", format!("unread {key}"))
    };
    let read = item(
        "row-read",
        text,
        if unread {
            "Take the unread dot off"
        } else {
            "Put the unread dot on"
        },
        &verb,
    );
    items.push(if !model::eq(&kind, "session") {
        off(
            read,
            "Only a chat a process holds or a tab has open keeps an unread dot",
        )
    } else if !model::row_markable(row) {
        off(read, "It is working - the dot follows when its turn ends")
    } else {
        read
    });

    let lengths = [
        ("1 hour", "1h", "for an hour"),
        ("4 hours", "4h", "for four hours"),
        ("Until tomorrow, 08:00", "tomorrow", "until 08:00 tomorrow"),
    ];
    let snooze = item("row-snooze", "Snooze", "", "");
    items.push(if has_sid && !job {
        Item {
            sub: lengths
                .iter()
                .map(|(text, word, when)| {
                    item(
                        "snooze-pick",
                        text,
                        &format!(
                            "Off the list {when} - back sooner if it waits on you or finishes a turn"
                        ),
                        &format!("snooze {key} {word}"),
                    )
                })
                .collect(),
            ..snooze
        }
    } else if job {
        off(snooze, "A job is not snoozed - only a chat")
    } else {
        off(snooze, "Only a chat can be snoozed - this one has no session")
    });

    let open = item(
        "row-open",
        "Open",
        if model::row_terminal_pids(row).is_empty() {
            "Open the chat in VS Code"
        } else {
            model::TERMINAL_OPEN_TIP
        },
        &format!("open {key}"),
    );
    items.push(if model::row_openable(row) {
        open
    } else {
        let why = if model::row_in_vscode(row) {
            model::IN_VSCODE_TIP
        } else {
            "It cannot be opened from here"
        };
        off(open, why)
    });

    items.push(separator());
    let archive = item(
        "row-archive",
        "Archive",
        "Move the chat to the archive and off the list",
        &format!("archive {key}"),
    );
    items.push(if job {
        off(archive, "A job is not archived - only a Claude chat")
    } else if model::eq(&model::s(row, "provider"), "copilotcli") {
        off(archive, model::copilot_delete_tip(row))
    } else if !model::eq(&model::s(row, "provider"), "claude") {
        off(archive, "Only a Claude chat is archived")
    } else if !has_sid {
        off(
            archive,
            "Only a Claude chat is archived - this one has no session",
        )
    } else if !model::row_deletable(row) {
        off(
            archive,
            "In use - not archived while it works, waits on you or runs in a terminal",
        )
    } else {
        archive
    });
    items
}

/// Queue a task...: the list of tasks of the row's VS Code window, in every
/// task's menu, and in a chat's while its folder has a window open
/// (App::open_row_menu).
pub fn queue_item(key: &str) -> Item {
    item(
        "task-queue",
        "Queue a task...",
        model::TASK_QUEUE_TIP,
        &format!("queue {key}"),
    )
}

/// The Skin submenu (docs/skin-pack.md section 3): the packs in
/// skin::scan's order, Default first, as radios, the one on show dotted,
/// each with its version as its tip; a broken one greyed, its reason its tip
/// and no verb. Import, export, refresh and the skin's own choices are the
/// Settings window's.
fn skin_menu(m: &MenuIn) -> Item {
    let sub = m
        .skins
        .iter()
        .map(|p| match &p.broken {
            Some(e) => Item {
                grayed: true,
                radio: true,
                ..item("skin-pack", &p.name, &e.to_string(), "")
            },
            None => Item {
                checked: p.id == m.skin_on,
                radio: true,
                ..item(
                    "skin-pack",
                    &p.name,
                    &if p.version.is_empty() {
                        String::new()
                    } else {
                        format!("version {}", p.version)
                    },
                    &format!("skin {}", p.id),
                )
            },
        })
        .collect();
    Item {
        sub,
        ..item("skin", "Skin", "", "")
    }
}

/// The items depth first, a submenu's after its head: the order the
/// drive finds a pick in.
pub fn flat(items: &[Item]) -> Vec<&Item> {
    let mut out = Vec::new();
    for it in items {
        out.push(it);
        out.extend(flat(&it.sub));
    }
    out
}

/// A tray text as shown: in a panel-only build (app::PANEL_ONLY) the
/// tool's name, `Mk.5`, is Chat Manager's - the panel's own tips and the
/// host's balloon titles alike.
fn brand(text: &str) -> std::borrow::Cow<'_, str> {
    if crate::app::PANEL_ONLY && text.contains("Mk.5") {
        text.replace("Mk.5", "Chat Manager").into()
    } else {
        text.into()
    }
}

/// A hotkey as model::parse_hotkey reads it (RegisterHotKey's modifiers and
/// virtual key) in global-hotkey's names, for the Mac twin; None for a key
/// it cannot say. Here, not in the twin, so its tests run on Windows too.
/// Alt is Option there and Win is Command.
#[cfg(any(test, not(windows)))]
fn global_key(k: &model::Hotkey) -> Option<global_hotkey::hotkey::HotKey> {
    use Code::*;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    const LETTERS: [Code; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [Code; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    const FUNCTIONS: [Code; 24] = [
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20,
        F21, F22, F23, F24,
    ];
    let code = match k.vk {
        0x41..=0x5A => LETTERS[(k.vk - 0x41) as usize],
        0x30..=0x39 => DIGITS[(k.vk - 0x30) as usize],
        0x70..=0x87 => FUNCTIONS[(k.vk - 0x70) as usize],
        _ => return None,
    };
    let mut mods = Modifiers::empty();
    for (bit, m) in [
        (1, Modifiers::ALT),
        (2, Modifiers::CONTROL),
        (4, Modifiers::SHIFT),
        (8, Modifiers::META),
    ] {
        if k.mods & bit != 0 {
            mods |= m;
        }
    }
    Some(HotKey::new(Some(mods), code))
}

/// The picture under the tray's dot, a skin's still (still): straight
/// RGBA, rows top first.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Art {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

/// A skin's still for the tray (docs/skin-pack.md, skin.json's `tray`):
/// frame `frame` of the `mood` atlas cut to `crop`, as the prototype's
/// stillOf cuts its tray icon from a frame. With no `tray`, or one whose
/// mood wears another's atlas, frame 0 of `ready` (idle's, in a pack with no
/// ready) cut to the square at its middle. The sheet is streamed for this alone, its crop's rows kept and
/// the rest never held ([cut_png]); the error names the file. A pack's
/// stills/tray.png comes first ([still_of]).
pub fn still(skin: &Skin) -> Result<Art, String> {
    let (mood, frame, crop) = match &skin.manifest.tray {
        Some(t) if skin.atlas(t.mood).is_some() => (t.mood, t.frame, Some(t.crop)),
        _ => (Mood::Ready, 0, None),
    };
    let a = skin.atlas_for(mood);
    let file = format!("moods/{}.png", skin.face(mood).as_str());
    let [fx, fy, fw, fh] = a.meta.clip(frame);
    let [x, y, w, h] = crop.unwrap_or_else(|| {
        let s = fw.min(fh);
        [(fw - s) / 2, (fh - s) / 2, s, s]
    });
    a.png
        .bytes()
        .map_err(|e| format!("cannot be read: {e}"))
        .and_then(|b| cut_png(&b, &a.meta, [fx + x, fy + y, w, h]))
        .map_err(|e| format!("{file}: {e}"))
}

/// A pack's own still, its stills/tray.png (skin::TRAY_PNG): square, at
/// most skin::MAX_STILL_PX a side and skin::MAX_PNG_BYTES on disk. None
/// where the pack ships none; the error the rule it breaks.
pub fn tray_png(skin: &Skin) -> Option<Result<Art, String>> {
    let png = skin.tray_png()?;
    let read = || -> Result<Art, String> {
        let len = png.len().map_err(|e| format!("cannot be read: {e}"))?;
        if len > skin::MAX_PNG_BYTES {
            return Err(format!("{len} bytes on disk, over {}", skin::MAX_PNG_BYTES));
        }
        square(&png.bytes().map_err(|e| format!("cannot be read: {e}"))?)
    };
    Some(read())
}

/// A square PNG of at most skin::MAX_STILL_PX a side, decoded.
fn square(bytes: &[u8]) -> Result<Art, String> {
    let (w, h) = skin::png_size(bytes).ok_or("not a PNG")?;
    if w != h {
        return Err(format!("{w}x{h} is not square"));
    }
    let max = skin::MAX_STILL_PX;
    if w > max {
        return Err(format!("{w}x{h}, over {max}x{max}"));
    }
    let side = w as u32;
    let meta = skin::AtlasMeta {
        frames: 1,
        fps: 1,
        w: side,
        h: side,
        cols: 1,
        rows: 1,
        play: skin::Play::Loop,
    };
    let px = anim::decode_straight(bytes, &meta)?;
    Ok(Art {
        w: side as usize,
        h: side as usize,
        rgba: px.as_bytes().to_vec(),
    })
}

/// A side of the face Settings > Skin shows by a pack's name, in pixels:
/// its 24 px at up to 200%.
const FACE_PX: usize = 48;

/// The pack's still, small, for its row in Settings > Skin. Nothing is
/// logged: the tray says what is wrong with a still when the pack is worn.
pub fn face(skin: &Skin) -> Option<Art> {
    pick_still(skin).0.map(|a| small(&a))
}

/// The same of a PNG in the exe (packget::Offer.face).
pub fn face_of_png(bytes: &[u8]) -> Option<Art> {
    square(bytes).ok().map(|a| small(&a))
}

fn small(a: &Art) -> Art {
    let straight = |p: [f64; 4]| {
        let of = |c: f64| (c / p[3].max(1e-9) * 255.0).round() as u8;
        [of(p[0]), of(p[1]), of(p[2]), (p[3] * 255.0).round() as u8]
    };
    Art {
        w: FACE_PX,
        h: FACE_PX,
        rgba: scaled(a, FACE_PX).into_iter().flat_map(straight).collect(),
    }
}

/// The tray's still and what to log of it, one line each: the pack's
/// stills/tray.png where it ships one that passes; else its [still],
/// a tray.png that fails said; else the default skin's still (the
/// shard, its own tray.png), the crop that failed said.
fn pick_still(skin: &Skin) -> (Option<Art>, Vec<String>) {
    let mut notes = Vec::new();
    match tray_png(skin) {
        Some(Ok(a)) => return (Some(a), notes),
        Some(Err(e)) => notes.push(format!(
            "skin {}: {}: {e}; the tray's still is its crop",
            skin.id(),
            skin::TRAY_PNG
        )),
        None => {}
    }
    match still(skin) {
        Ok(a) => (Some(a), notes),
        Err(e) => {
            notes.push(format!(
                "skin {}: {e}; the tray's still is the default's",
                skin.id()
            ));
            let d = Skin::default();
            let a = tray_png(&d).and_then(Result::ok).or_else(|| still(&d).ok());
            (a, notes)
        }
    }
}

/// [pick_still], its notes in the self log.
pub fn still_of(skin: &Skin) -> Option<Art> {
    let (a, notes) = pick_still(skin);
    for n in &notes {
        selflog::line(n);
    }
    a
}

/// The rect [x, y, w, h] of straight RGBA rows `stride` pixels wide.
fn cut(rgba: &[u8], stride: u32, [x, y, w, h]: [u32; 4]) -> Art {
    let (stride, x, w) = (stride as usize, x as usize, w as usize);
    let rgba = (y as usize..(y + h) as usize)
        .flat_map(|row| {
            let at = (row * stride + x) * 4;
            rgba[at..at + w * 4].iter().copied()
        })
        .collect();
    Art {
        w,
        h: h as usize,
        rgba,
    }
}

/// The rect [x, y, w, h] of a mood sheet's PNG, as [cut] of
/// anim::decode_straight gives it, but decoded row by row and stopped at
/// the rect's last row: only the rect's rows are kept, so the whole sheet
/// (up to 20 MiB) never exists. The same checks and words as
/// decode_straight; an interlaced PNG, whose rows come in passes, takes
/// that whole path.
fn cut_png(bytes: &[u8], meta: &skin::AtlasMeta, rect: [u32; 4]) -> Result<Art, String> {
    let bad = |e: png::DecodingError| format!("does not decode: {e}");
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut r = d.read_info().map_err(bad)?;
    if r.info().interlaced {
        drop(r);
        let sheet = anim::decode_straight(bytes, meta)?;
        return Ok(cut(sheet.as_bytes(), sheet.width(), rect));
    }
    let (w, h) = (r.info().width, r.info().height);
    let size = u64::from(w) * u64::from(h) * 4;
    if size > skin::MAX_DECODED_BYTES {
        return Err(format!(
            "{w}x{h} is {size} bytes decoded, over {}",
            skin::MAX_DECODED_BYTES
        ));
    }
    let (sw, sh) = meta.sheet();
    if (w, h) != (sw, sh) {
        return Err(format!(
            "{w}x{h} is not the {sw}x{sh} sheet its frame data gives"
        ));
    }
    let bpp = match r.output_color_type() {
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => 2,
        (c, b) => return Err(format!("decodes to {c:?} at {b:?}, not 8-bit RGBA")),
    };
    let [x, y, cw, ch] = rect.map(|v| v as usize);
    let mut rgba = Vec::with_capacity(cw * ch * 4);
    for row in 0..y + ch {
        let line = r
            .next_row()
            .map_err(bad)?
            .ok_or("does not decode: the rows end early")?
            .data();
        if row < y {
            continue;
        }
        let line = &line[x * bpp..(x + cw) * bpp];
        if bpp == 4 {
            rgba.extend_from_slice(line);
        } else {
            let ga = line.as_chunks::<2>().0;
            rgba.extend(ga.iter().flat_map(|s| [s[0], s[0], s[0], s[1]]));
        }
    }
    Ok(Art { w: cw, h: ch, rgba })
}

/// The art at `n` square: each pixel the average of what it covers of
/// the art, premultiplied, 0 to 1. WPF's DrawImage was HighQualityBicubic
/// - near, not the same.
fn scaled(a: &Art, n: usize) -> Vec<[f64; 4]> {
    let (sx, sy) = (a.w as f64 / n as f64, a.h as f64 / n as f64);
    let mut out = vec![[0.0; 4]; n * n];
    for ty in 0..n {
        let (y0, y1) = (ty as f64 * sy, (ty + 1) as f64 * sy);
        for tx in 0..n {
            let (x0, x1) = (tx as f64 * sx, (tx + 1) as f64 * sx);
            let mut acc = [0.0f64; 4];
            for y in (y0.floor() as usize)..(y1.ceil() as usize).min(a.h) {
                let wy = (y1.min(y as f64 + 1.0) - y0.max(y as f64)).max(0.0);
                for x in (x0.floor() as usize)..(x1.ceil() as usize).min(a.w) {
                    let wx = (x1.min(x as f64 + 1.0) - x0.max(x as f64)).max(0.0);
                    let p = &a.rgba[(y * a.w + x) * 4..][..4];
                    let al = f64::from(p[3]) / 255.0;
                    let wt = wx * wy;
                    for c in 0..3 {
                        acc[c] += f64::from(p[c]) / 255.0 * al * wt;
                    }
                    acc[3] += al * wt;
                }
            }
            out[ty * n + tx] = acc.map(|v| v / (sx * sy));
        }
    }
    out
}

/// An ellipse filling the box (x, y, w, h) in `argb`, over what is there
/// (source over, premultiplied), its edge anti-aliased by 4 x 4 samples
/// a pixel - FillEllipse with AntiAlias and HighQuality pixel offsets,
/// pixel i covering i to i + 1.
fn ellipse(px: &mut [[f64; 4]], n: usize, (x, y, w, h): (f64, f64, f64, f64), argb: u32) {
    let (rx, ry) = (w / 2.0, h / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    let (cx, cy) = (x + rx, y + ry);
    let a = f64::from(argb >> 24) / 255.0;
    let rgb = [(argb >> 16) & 255, (argb >> 8) & 255, argb & 255].map(|c| f64::from(c) / 255.0);
    for j in 0..n {
        for i in 0..n {
            let mut hit = 0u32;
            for l in 0..4 {
                for k in 0..4 {
                    let dx = (i as f64 + (f64::from(k) + 0.5) / 4.0 - cx) / rx;
                    let dy = (j as f64 + (f64::from(l) + 0.5) / 4.0 - cy) / ry;
                    if dx * dx + dy * dy <= 1.0 {
                        hit += 1;
                    }
                }
            }
            if hit == 0 {
                continue;
            }
            let al = a * f64::from(hit) / 16.0;
            let p = &mut px[j * n + i];
            for c in 0..3 {
                p[c] = rgb[c] * al + p[c] * (1.0 - al);
            }
            p[3] = al + p[3] * (1.0 - al);
        }
    }
}

/// The tray icon's pixels, `n` square, straight BGRA rows top first, as
/// Set-ChatOverlayTrayColor draws them: the art - the skin's still where
/// it has one, a crop not square stretched to the square - and at its
/// bottom right a dot half the icon wide in `dot` (ARGB), ringed a
/// sixteenth of it (a pixel at least) in `ring` (RGB) - or, with no art,
/// the dot alone, 22/32
/// wide, unringed. [Math]::Round's halves go to even, as here.
pub fn picture(n: usize, dot: u32, ring: u32, art: Option<&Art>) -> Vec<u8> {
    let mut px = match art {
        Some(a) => scaled(a, n),
        None => vec![[0.0; 4]; n * n],
    };
    let nf = n as f64;
    if art.is_some() {
        let d = (nf * 0.5).round_ties_even();
        let r = (nf / 16.0).round_ties_even().max(1.0);
        ellipse(&mut px, n, (nf - d, nf - d, d, d), 0xFF00_0000 | ring);
        ellipse(
            &mut px,
            n,
            (nf - d + r, nf - d + r, d - 2.0 * r, d - 2.0 * r),
            dot,
        );
    } else {
        let (at, size) = (nf * 5.0 / 32.0, nf * 22.0 / 32.0);
        ellipse(&mut px, n, (at, at, size, size), dot);
    }
    let byte = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let mut out = Vec::with_capacity(n * n * 4);
    for p in px {
        let a = p[3];
        let un = |c: f64| if a > 0.0 { byte(c / a) } else { 0 };
        out.extend([un(p[2]), un(p[1]), un(p[0]), byte(a)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(px: &[u8], n: usize, x: usize, y: usize) -> [u8; 4] {
        px[(y * n + x) * 4..][..4].try_into().unwrap()
    }

    /// A folder of its own beside the test exe, emptied first.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("trayicon-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A w x h RGBA PNG, each pixel [x * 10, y * 10, 200, 255]: where a
    /// cut came from reads off its pixels.
    fn sheet_png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().unwrap();
            let px: Vec<u8> = (0..h)
                .flat_map(|y| (0..w).flat_map(move |x| [(x * 10) as u8, (y * 10) as u8, 200, 255]))
                .collect();
            wr.write_image_data(&px).unwrap();
            wr.finish().unwrap();
        }
        out
    }

    /// A synthetic pack `mini` in <data>/skins/: an 8 x 6 mascot at scale
    /// 1, idle and ready two frames each on one 16 x 6 row, `tray` as
    /// given (JSON, or empty for none), ready's sheet the bytes given.
    fn mini(data: &std::path::Path, tray: &str, ready_png: &[u8]) {
        let dir = data.join("skins").join("mini");
        std::fs::create_dir_all(dir.join("moods")).unwrap();
        let tray = if tray.is_empty() {
            String::new()
        } else {
            format!(", \"tray\": {tray}")
        };
        let skin_json = format!(
            r#"{{ "format": 1, "id": "mini", "name": "Mini", "voice": "MINI",
            "mascot": {{ "w": 8, "h": 6, "scale": 1 }}, "moods": ["idle", "ready"]{tray} }}"#
        );
        std::fs::write(dir.join("skin.json"), skin_json).unwrap();
        let frames = r#"{ "frames": 2, "fps": 10, "w": 8, "h": 6, "cols": 2 }"#;
        for m in ["idle", "ready"] {
            std::fs::write(dir.join(format!("moods/{m}.json")), frames).unwrap();
        }
        std::fs::write(dir.join("moods/idle.png"), sheet_png(16, 6)).unwrap();
        std::fs::write(dir.join("moods/ready.png"), ready_png).unwrap();
    }

    fn px(a: &Art, x: usize, y: usize) -> [u8; 4] {
        at(&a.rgba, a.w, x, y)
    }

    /// The pack's `tray`: frame 1 of ready cut to [2, 1, 3, 2] is the
    /// sheet's pixels from (10, 1); with no `tray`, frame 0 of ready cut to
    /// the 6 x 6 square at its middle, from (1, 0).
    #[test]
    fn a_still_is_its_tray_crop_of_a_synthetic_atlas() {
        let data = scratch("crop");
        mini(
            &data,
            r#"{ "mood": "ready", "frame": 1, "crop": [2, 1, 3, 2] }"#,
            &sheet_png(16, 6),
        );
        let a = still(&skin::load(&data, "mini").unwrap()).unwrap();
        assert_eq!((a.w, a.h, a.rgba.len()), (3, 2, 3 * 2 * 4));
        assert_eq!(px(&a, 0, 0), [100, 10, 200, 255]);
        assert_eq!(px(&a, 2, 1), [120, 20, 200, 255]);
        let _ = std::fs::remove_dir_all(&data);

        let data = scratch("no-tray");
        mini(&data, "", &sheet_png(16, 6));
        let a = still(&skin::load(&data, "mini").unwrap()).unwrap();
        assert_eq!((a.w, a.h), (6, 6));
        assert_eq!(px(&a, 0, 0), [10, 0, 200, 255]);
        assert_eq!(px(&a, 5, 5), [60, 50, 200, 255]);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The default skin's crop: its `tray`, ready's frame 0 cut to
    /// [80, 60, 160, 160], some of it solid. A pack whose ready sheet
    /// passes the loader but does not decode gets the default's still in
    /// its place - the shard, its stills/tray.png, not that crop - in
    /// one note.
    #[test]
    fn the_default_crop_is_its_tray_and_its_still_stands_in_for_a_broken_one() {
        let d = Skin::default();
        let a = still(&d).unwrap();
        assert_eq!((a.w, a.h), (160, 160));
        let r = d.atlas(Mood::Ready).unwrap();
        let sheet = anim::decode_straight(&r.png.bytes().unwrap(), &r.meta).unwrap();
        let s = sheet.as_bytes();
        let w = sheet.width() as usize;
        assert_eq!(px(&a, 0, 0), at(s, w, 80, 60));
        assert_eq!(px(&a, 159, 159), at(s, w, 239, 219));
        assert!(a.rgba.chunks(4).any(|p| p[3] == 255), "some of it solid");

        let data = scratch("broken");
        mini(&data, "", &sheet_png(16, 6)[..33]);
        let s = skin::load(&data, "mini").unwrap();
        let e = still(&s).unwrap_err();
        assert!(e.starts_with("moods/ready.png: does not decode: "), "{e}");
        let (got, notes) = pick_still(&s);
        assert_eq!(got, tray_png(&d).unwrap().ok());
        assert_ne!(got, Some(a));
        assert_eq!(
            notes,
            [format!("skin mini: {e}; the tray's still is the default's")]
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The streamed cut is the whole-sheet one, byte for byte
    /// (decode_straight, then cut): the default's crop, a crop in a synthetic
    /// sheet's last row band, and a grey+alpha sheet; a sheet that is not
    /// the frame data's says what decode_straight says.
    #[test]
    fn the_streamed_cut_is_the_whole_sheets_cut() {
        let same = |bytes: &[u8], meta: &skin::AtlasMeta, rect: [u32; 4]| {
            let sheet = anim::decode_straight(bytes, meta).unwrap();
            let want = cut(sheet.as_bytes(), sheet.width(), rect);
            assert_eq!(cut_png(bytes, meta, rect).unwrap(), want, "{rect:?}");
        };
        let d = Skin::default();
        let r = d.atlas(Mood::Ready).unwrap();
        same(&r.png.bytes().unwrap(), &r.meta, [80, 60, 160, 160]);
        let [fx, _, fw, _] = r.meta.clip(0);
        let (_, sheet_h) = r.meta.sheet();
        same(&r.png.bytes().unwrap(), &r.meta, [fx, sheet_h - 20, fw, 20]);
        assert_eq!(still(&d).unwrap().rgba.len(), 160 * 160 * 4);

        let meta = skin::AtlasMeta {
            frames: 2,
            fps: 10,
            w: 8,
            h: 6,
            cols: 2,
            rows: 1,
            play: skin::Play::Loop,
        };
        let bytes = sheet_png(16, 6);
        same(&bytes, &meta, [10, 4, 3, 2]);
        same(&bytes, &meta, [0, 0, 16, 6]);

        let mut ga = Vec::new();
        {
            let mut e = png::Encoder::new(&mut ga, 16, 6);
            e.set_color(png::ColorType::GrayscaleAlpha);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().unwrap();
            let px: Vec<u8> = (0..6u8)
                .flat_map(|y| (0..16u8).flat_map(move |x| [x * 10 + y, 255 - x]))
                .collect();
            wr.write_image_data(&px).unwrap();
            wr.finish().unwrap();
        }
        same(&ga, &meta, [9, 3, 5, 3]);

        let e = cut_png(&sheet_png(8, 6), &meta, [0, 0, 2, 2]).unwrap_err();
        assert_eq!(e, "8x6 is not the 16x6 sheet its frame data gives");
    }

    /// The built-in's still is the shard, skins/default/stills/tray.png
    /// as make_chip.py draws it: 128 square, clear at its corners, solid
    /// red on the blade's face; picked over the default's crop with
    /// nothing said.
    #[test]
    fn the_default_still_is_the_chip() {
        let d = Skin::default();
        let a = tray_png(&d)
            .expect("the built-in ships stills/tray.png")
            .unwrap();
        assert_eq!((a.w, a.h, a.rgba.len()), (128, 128, 128 * 128 * 4));
        for (x, y) in [(0, 0), (127, 0), (0, 127), (127, 127)] {
            assert_eq!(px(&a, x, y)[3], 0, "corner {x},{y}");
        }
        let face = px(&a, 40, 50);
        assert!(
            face[3] == 255 && face[0] > 200 && face[1] < 60 && face[2] < 60,
            "{face:?}"
        );
        assert_eq!(pick_still(&d), (Some(a), vec![]));
    }

    /// A pack's stills/tray.png wins over its `tray` crop, with nothing
    /// said; a pack with none keeps its crop, nothing said either.
    /// A face is the still at 48 px a side, straight alpha: a half-clear red
    /// stays red.
    #[test]
    fn a_face_is_the_still_made_small() {
        let a = face(&Skin::default()).unwrap();
        assert_eq!((a.w, a.h, a.rgba.len()), (48, 48, 48 * 48 * 4));
        assert!(a.rgba.chunks(4).any(|p| p[3] == 255));
        let red = Art {
            w: 96,
            h: 96,
            rgba: [255, 0, 0, 128].repeat(96 * 96),
        };
        assert!(small(&red).rgba.chunks(4).all(|p| p == [255, 0, 0, 128]));
        for o in &crate::packget::OFFERS {
            assert_eq!(face_of_png(o.face).unwrap().w, 48, "{}", o.id);
        }
    }

    #[test]
    fn a_packs_tray_png_wins_over_its_crop() {
        let data = scratch("tray-png");
        mini(
            &data,
            r#"{ "mood": "ready", "frame": 1, "crop": [2, 1, 3, 2] }"#,
            &sheet_png(16, 6),
        );
        let s = skin::load(&data, "mini").unwrap();
        let crop = still(&s).unwrap();
        assert_eq!(pick_still(&s), (Some(crop), vec![]));
        let stills = data.join("skins").join("mini").join("stills");
        std::fs::create_dir_all(&stills).unwrap();
        std::fs::write(stills.join("tray.png"), sheet_png(4, 4)).unwrap();
        let (got, notes) = pick_still(&s);
        let a = got.unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!((a.w, a.h), (4, 4));
        assert_eq!(px(&a, 0, 0), [0, 0, 200, 255]);
        assert_eq!(px(&a, 3, 2), [30, 20, 200, 255]);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A stills/tray.png that breaks a rule - not square, over 1024 a
    /// side, not a PNG, cut short - gives the pack's crop and one note
    /// naming the file and the rule.
    #[test]
    fn a_bad_tray_png_gives_the_crop_in_one_note() {
        let data = scratch("tray-png-bad");
        mini(
            &data,
            r#"{ "mood": "ready", "frame": 1, "crop": [2, 1, 3, 2] }"#,
            &sheet_png(16, 6),
        );
        let s = skin::load(&data, "mini").unwrap();
        let crop = still(&s).unwrap();
        let stills = data.join("skins").join("mini").join("stills");
        std::fs::create_dir_all(&stills).unwrap();
        let cases: [(Vec<u8>, &str); 4] = [
            (sheet_png(6, 4), "6x4 is not square"),
            (sheet_png(1025, 1025), "1025x1025, over 1024x1024"),
            (b"not a png at all, just text".to_vec(), "not a PNG"),
            (sheet_png(4, 4)[..40].to_vec(), "does not decode: "),
        ];
        for (bytes, rule) in cases {
            std::fs::write(stills.join("tray.png"), bytes).unwrap();
            let (got, notes) = pick_still(&s);
            assert_eq!(got.as_ref(), Some(&crop), "{rule}");
            assert_eq!(notes.len(), 1, "{notes:?}");
            let lead = format!("skin mini: stills/tray.png: {rule}");
            assert!(notes[0].starts_with(&lead), "{}", notes[0]);
            assert!(
                notes[0].ends_with("; the tray's still is its crop"),
                "{}",
                notes[0]
            );
        }
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_dot_sits_bottom_right_in_its_ring() {
        // n 32: the dot's box 16 wide at (16, 16), the ring 2; the dot
        // inside it from 18 to 30
        let (dot, ring) = (0xFFF5_B942, 0xE8_003A);
        let a = still(&Skin::default()).unwrap();
        let px = picture(32, dot, ring, Some(&a));
        assert_eq!(
            at(&px, 32, 24, 24),
            [0x42, 0xB9, 0xF5, 255],
            "the dot's middle"
        );
        assert_eq!(
            at(&px, 32, 17, 24),
            [0x3A, 0x00, 0xE8, 255],
            "the ring left of it"
        );
        assert_eq!(
            at(&px, 32, 24, 17),
            [0x3A, 0x00, 0xE8, 255],
            "the ring above it"
        );
        assert_eq!(
            at(&px, 32, 0, 0)[3],
            (scaled(&a, 32)[0][3] * 255.0).round() as u8,
            "its corner as the still has it"
        );
    }

    #[test]
    fn with_no_art_the_dot_alone_and_clear_round_it() {
        let px = picture(16, 0xFF4C_C38A, 0xE8_003A, None);
        assert_eq!(at(&px, 16, 8, 8), [0x8A, 0xC3, 0x4C, 255]);
        for (x, y) in [(0, 0), (15, 0), (0, 15), (15, 15)] {
            assert_eq!(at(&px, 16, x, y)[3], 0, "corner {x},{y}");
        }
        // no ring colour anywhere
        assert!(
            px.chunks(4)
                .all(|p| p[3] == 0 || (p[0], p[1], p[2]) == (0x8A, 0xC3, 0x4C))
        );
    }

    fn menu_in<'a>(ask: Option<&'a Value>) -> MenuIn<'a> {
        MenuIn {
            tray: true,
            queue_up: false,
            ask,
            scene_on: false,
            version: "0.10.22",
            hotkey_text: "Ctrl+Alt+Shift+O",
            hotkey_held: true,
            next_text: "Ctrl+Alt+Shift+U",
            next_held: true,
            skins: &[],
            skin_on: "default",
            disguised: false,
            snoozed: &[],
            now_ms: 0,
        }
    }

    fn names(items: &[Item]) -> Vec<&'static str> {
        items.iter().map(|i| i.name).collect()
    }

    /// The item called `name` at any depth (flat's order).
    fn found(items: &[Item], name: &str) -> Item {
        flat(items)
            .into_iter()
            .find(|i| i.name == name)
            .unwrap()
            .clone()
    }

    /// The Skin submenu of the tray's menu, the full build's.
    fn skin_of(m: &MenuIn) -> Vec<Item> {
        found(&menu_of(m, false), "skin").sub
    }

    #[test]
    fn the_menu_has_its_items_in_their_order() {
        let items = menu_of(&menu_in(None), false);
        assert_eq!(
            names(&items),
            [
                "console",
                "next",
                "",
                "panel-view",
                "character-view",
                "skin",
                "settings",
                "",
                "version",
                "hotkey",
                "",
                "exit"
            ]
        );
        // the bar's × minimizes to the tray: Exit, the menu's last, closes
        let exit = items.last().unwrap();
        assert_eq!((exit.text.as_str(), exit.verb.as_str()), ("Exit", "close"));
        assert!(!exit.grayed);
        let by = |n: &str| found(&items, n);
        assert!(by("console").bold);
        // one item, no submenu: the window holds what it held
        let set = by("settings");
        assert_eq!(
            (set.text.as_str(), set.verb.as_str(), set.grayed),
            ("Settings...", "settings", false)
        );
        assert_eq!(
            set.tip,
            "The theme, the panel, the skin, phone alerts and maintenance - in a window of its own"
        );
        assert!(set.sub.is_empty());
        assert_eq!(
            (by("version").text.as_str(), by("version").grayed),
            ("Cyberdeck Mk.5 0.10.22", true)
        );
        assert_eq!(by("hotkey").text, "hotkey  Ctrl+Alt+Shift+O");
        // the bar, the gauges and the Settings window do these: the menu has
        // no copy of them
        let all = flat(&items);
        for gone in [
            "lock",
            "hide",
            "fold",
            "refresh",
            "reset",
            "quit",
            "phone",
            "maintenance",
            "demo",
            "lines",
            "theme",
            "skin-refresh",
            "skin-import",
            "skin-export",
        ] {
            assert!(!all.iter().any(|i| i.name == gone), "{gone}");
        }

        // a panel-only build (app::PANEL_ONLY): no views, no Skin
        let items = menu_of(&menu_in(None), true);
        assert_eq!(
            names(&items),
            [
                "console", "next", "", "settings", "", "version", "hotkey", "", "exit"
            ]
        );
        assert_eq!(
            found(&items, "settings").tip,
            "The theme, the panel, phone alerts and maintenance - in a window of its own"
        );
        assert_eq!(found(&items, "version").text, "Chat Manager 0.10.22");
        // Snoozed stands after the next chat's item, ahead of the separator, in both
        let snoozed = [json!({"sessionId": "a", "title": "A", "until": 1})];
        let list: Vec<&Value> = snoozed.iter().collect();
        let mut m = menu_in(None);
        m.snoozed = &list;
        for panel_only in [false, true] {
            assert_eq!(
                names(&menu_of(&m, panel_only))[..4],
                ["console", "next", "snoozed", ""],
                "panel_only {panel_only}"
            );
        }
    }

    /// The queue's item says what a pick does: open, or close the column up.
    #[test]
    fn the_queues_item_follows_the_column() {
        let mut m = menu_in(None);
        let word = |m: &MenuIn| {
            let i = found(&menu_spec(m), "console");
            (i.text, i.verb)
        };
        assert_eq!(word(&m), ("Open queue".into(), "queue on".into()));
        m.queue_up = true;
        assert_eq!(word(&m), ("Close queue".into(), "queue off".into()));
    }

    /// On the overlay the bar has the queue's button, so its menu has no
    /// Open queue, and no separator is left at the top or doubled.
    #[test]
    fn open_queue_is_in_the_trays_menu_alone() {
        let ask = json!({"count": 1, "keys": ["a1"], "titles": ["one"]});
        let snoozed = [json!({"sessionId": "a", "title": "A", "until": 1})];
        let list: Vec<&Value> = snoozed.iter().collect();
        for ask in [None, Some(&ask)] {
            for snoozed in [&[][..], &list[..]] {
                for panel_only in [false, true] {
                    let mut m = menu_in(ask);
                    m.snoozed = snoozed;
                    let tray = menu_of(&m, panel_only);
                    assert!(tray.iter().any(|i| i.name == "console"));
                    m.tray = false;
                    let got = names(&menu_of(&m, panel_only));
                    assert!(!got.contains(&"console"), "{got:?}");
                    assert!(!got[0].is_empty(), "{got:?}");
                    assert!(!got.windows(2).any(|w| w == ["", ""]), "{got:?}");
                }
            }
        }
    }

    /// End demo stands before Settings... while a scene runs, and only then;
    /// never in a panel-only build.
    #[test]
    fn end_demo_is_there_only_while_a_scene_runs() {
        let mut m = menu_in(None);
        assert!(!menu_of(&m, false).iter().any(|i| i.name == "demo"));
        m.scene_on = true;
        let items = menu_of(&m, false);
        let at = items.iter().position(|i| i.name == "demo").unwrap();
        assert_eq!(names(&items)[at - 1..at + 2], ["skin", "demo", "settings"]);
        let end = &items[at];
        assert_eq!(
            (end.text.as_str(), end.verb.as_str(), end.grayed),
            ("End demo", "end", false)
        );
        assert!(!menu_of(&m, true).iter().any(|i| i.name == "demo"));
    }

    #[test]
    fn the_menu_words_follow_the_state() {
        let mut m = menu_in(None);
        m.hotkey_held = false;
        assert_eq!(
            found(&menu_spec(&m), "hotkey").text,
            "hotkey  Ctrl+Alt+Shift+O (taken)"
        );
        m.hotkey_text = "none";
        assert_eq!(found(&menu_spec(&m), "hotkey").text, "no hotkey");
        let next = |m: &MenuIn| found(&menu_spec(m), "next").text;
        assert_eq!(next(&m), "Next chat that needs you\tCtrl+Alt+Shift+U");
        m.next_held = false;
        assert_eq!(next(&m), "Next chat that needs you");
    }

    #[test]
    fn an_ask_heads_the_menu_with_its_keys_in_the_verbs() {
        let ask = json!({"count": 2, "restart": 0, "keys": ["a1", "b2"], "titles": ["one", "two"]});
        let items = menu_spec(&menu_in(Some(&ask)));
        assert_eq!(names(&items)[..4], ["ask-go", "ask-leave", "", "console"]);
        assert_eq!(items[0].text, "Continue 2 cut-off chats");
        assert_eq!(items[0].tip, "one\ntwo");
        assert_eq!(items[0].verb, "ask-go a1,b2");
        assert_eq!(items[1].verb, "ask-leave a1,b2");
        assert_eq!(items[1].tip, model::ask_leave_tip(&ask));
        let one = json!({"count": 1, "keys": ["a1"], "titles": ["one"]});
        assert_eq!(
            menu_spec(&menu_in(Some(&one)))[0].text,
            "Continue 1 cut-off chat"
        );
        let none = json!({"count": 0});
        assert_eq!(menu_spec(&menu_in(Some(&none)))[0].name, "console");
    }

    fn pack(id: &str, name: &str, broken: Option<&str>) -> skin::Pack {
        skin::Pack {
            id: id.into(),
            name: name.into(),
            version: if broken.is_some() { "" } else { "1.2.0" }.into(),
            broken: broken.map(|r| skin::SkinError {
                file: "skin.json".into(),
                rule: r.into(),
            }),
        }
    }

    /// The Skin submenu: the packs alone, in the order given - Default
    /// first, as skin::scan has them - as radios, the one on show dotted and
    /// no other, a broken one greyed with its reason as its tip and nothing
    /// to pick. It follows the two views; a panel-only build has none.
    #[test]
    fn the_skin_menu_is_the_pack_pick_alone() {
        let packs = [
            pack("default", "Default", None),
            pack("alpha", "alpha", Some("missing")),
            pack("zed", "Zed & Co", None),
        ];
        let mut m = menu_in(None);
        (m.skins, m.skin_on) = (&packs, "zed");
        let items = menu_of(&m, false);
        let at = items.iter().position(|i| i.name == "skin").unwrap();
        assert_eq!(names(&items)[at - 1], "character-view");
        let head = &items[at];
        assert_eq!((head.text.as_str(), head.verb.as_str()), ("Skin", ""));
        let sub = &head.sub;
        assert_eq!(names(sub), ["skin-pack", "skin-pack", "skin-pack"]);
        let texts: Vec<&str> = sub.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["Default", "alpha", "Zed & Co"]);
        assert!(sub.iter().all(|i| i.radio && i.sub.is_empty()));
        let on = |sub: &[Item]| sub.iter().map(|i| i.checked).collect::<Vec<_>>();
        assert_eq!(on(sub), [false, false, true]);
        let greyed: Vec<bool> = sub.iter().map(|i| i.grayed).collect();
        assert_eq!(greyed, [false, true, false]);
        assert_eq!(
            (sub[1].tip.as_str(), sub[1].verb.as_str()),
            ("skin.json: missing", "")
        );
        assert_eq!(
            (sub[0].tip.as_str(), sub[0].verb.as_str()),
            ("version 1.2.0", "skin default")
        );
        assert_eq!(sub[2].verb, "skin zed");
        // the default on show: its dot alone
        m.skin_on = "default";
        assert_eq!(on(&skin_of(&m)), [true, false, false]);
        assert!(!flat(&menu_of(&m, true)).iter().any(|i| i.name == "skin"));
    }

    /// Panel view and Character view, ahead of the Skin submenu, never
    /// greyed whatever skin is picked, the built-in included: the one on
    /// show dotted, Panel view's verb `disguise on` and Character view's
    /// `disguise off` either way; the chord in each one's accelerator
    /// column, after a tab, as Windows right-aligns it.
    #[test]
    fn the_views_are_never_greyed_whatever_the_skin() {
        let mut m = menu_in(None);
        let by = |m: &MenuIn, n: &str| menu_of(m, false).into_iter().find(|i| i.name == n).unwrap();
        for (skin, disguised) in [
            ("default", false),
            ("default", true),
            ("zed", false),
            ("zed", true),
        ] {
            (m.skin_on, m.disguised) = (skin, disguised);
            let (p, c) = (by(&m, "panel-view"), by(&m, "character-view"));
            assert_eq!(
                (
                    p.text.as_str(),
                    p.checked,
                    p.radio,
                    p.grayed,
                    p.verb.as_str()
                ),
                (
                    "Panel view\tCtrl+Alt+Shift+D",
                    disguised,
                    true,
                    false,
                    "disguise on"
                ),
                "{skin} {disguised}"
            );
            assert_eq!(
                (
                    c.text.as_str(),
                    c.checked,
                    c.radio,
                    c.grayed,
                    c.verb.as_str()
                ),
                (
                    "Character view\tCtrl+Alt+Shift+D",
                    !disguised,
                    true,
                    false,
                    "disguise off"
                ),
                "{skin} {disguised}"
            );
        }
    }

    /// The menu opens to menu::LEVELS levels at most, each on a window of
    /// its own: the top, then Skin's packs, the snoozed chats or a row's
    /// Snooze lengths.
    #[test]
    fn the_menu_is_no_deeper_than_its_windows() {
        fn levels(items: &[Item]) -> usize {
            if items.is_empty() {
                0
            } else {
                1 + items.iter().map(|i| levels(&i.sub)).max().unwrap_or(0)
            }
        }
        let packs = [pack("default", "Default", None)];
        let mut m = menu_in(None);
        m.skins = &packs;
        let items = menu_of(&m, false);
        assert_eq!(levels(&items), crate::menu::LEVELS);
        // a row's menu, and the tray's with chats snoozed, stay within it
        assert!(levels(&row_menu(&chat("s:1", "idle"))) <= crate::menu::LEVELS);
        let snoozed = [json!({"sessionId": "a", "title": "A", "until": 1})];
        let list: Vec<&Value> = snoozed.iter().collect();
        m.snoozed = &list;
        assert!(levels(&menu_of(&m, false)) <= crate::menu::LEVELS);
    }

    fn chat(key: &str, status: &str) -> Value {
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
            "where": "vscode", "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c",
            "cwd": "C:/w", "unread": true })
    }

    /// Another provider's chat: opened where a terminal runs it, and not
    /// where VS Code has it with no watch tab.
    #[test]
    fn the_row_menu_opens_another_providers_chat_only_in_a_terminal() {
        let mut row = chat("s:7", "idle");
        row["provider"] = json!("codex");
        let open = &row_menu(&row)[2];
        assert_eq!(
            (open.grayed, open.tip.as_str()),
            (true, model::IN_VSCODE_TIP)
        );
        row["where"] = json!("terminal");
        row["pids"] = json!([4321]);
        let open = &row_menu(&row)[2];
        assert_eq!(
            (open.grayed, open.tip.as_str()),
            (false, model::TERMINAL_OPEN_TIP)
        );
        row["provider"] = json!("copilotcli");
        row["where"] = json!("vscode");
        row["pids"] = json!([]);
        assert_eq!(row_menu(&row)[4].tip, model::VSCODE_DELETE_TIP);
    }

    /// The items in their order, each verb carrying the row's key: Mark
    /// read (Mark unread once read), Snooze with its three lengths, Open,
    /// a separator, Archive.
    #[test]
    fn the_row_menu_has_its_items_and_the_rows_key_in_each_verb() {
        let mut row = chat("s:7", "idle");
        let items = row_menu(&row);
        assert_eq!(
            names(&items),
            ["row-read", "row-snooze", "row-open", "", "row-archive"]
        );
        assert!(
            items.iter().all(|i| !i.grayed),
            "a live idle chat takes all"
        );
        assert_eq!(
            (items[0].text.as_str(), items[0].verb.as_str()),
            ("Mark read", "read s:7")
        );
        row["unread"] = json!(false);
        let flipped = row_menu(&row);
        assert_eq!(
            (flipped[0].text.as_str(), flipped[0].verb.as_str()),
            ("Mark unread", "unread s:7")
        );
        let picks: Vec<(&str, &str, &str)> = items[1]
            .sub
            .iter()
            .map(|i| (i.name, i.text.as_str(), i.verb.as_str()))
            .collect();
        assert_eq!(
            picks,
            [
                ("snooze-pick", "1 hour", "snooze s:7 1h"),
                ("snooze-pick", "4 hours", "snooze s:7 4h"),
                (
                    "snooze-pick",
                    "Until tomorrow, 08:00",
                    "snooze s:7 tomorrow"
                ),
            ]
        );
        assert!(items[1].verb.is_empty(), "a head is never picked");
        assert_eq!(items[2].verb, "open s:7");
        assert_eq!(items[4].verb, "archive s:7");
    }

    /// What the row cannot take is greyed with no verb, no submenu and a
    /// tip that says why: Mark unread for a chat in a turn, either for a
    /// Recent line; Snooze for a job and a line with no session; Open
    /// where the chat has no folder; Archive for a chat in use, a job, one
    /// not Claude's.
    #[test]
    fn the_row_menu_greys_what_the_row_cannot_take() {
        // (what, the row, grey: read, snooze, open, archive)
        let with = |f: &dyn Fn(&mut Value)| {
            let mut r = chat("s:1", "idle");
            f(&mut r);
            r
        };
        let cases = [
            ("idle", chat("s:1", "idle"), [false, false, false, false]),
            (
                "busy",
                with(&|r| {
                    r["status"] = json!("busy");
                    r["unread"] = json!(false);
                }),
                [true, false, false, true],
            ),
            (
                // a dot on show can always be taken off
                "busy, unread",
                chat("s:1", "busy"),
                [false, false, false, true],
            ),
            (
                // its turn is over: the host keeps a dot set by hand
                "background work, read",
                with(&|r| {
                    r["status"] = json!("busy");
                    r["unread"] = json!(false);
                    r["background"] = json!({ "count": 1 });
                }),
                [false, false, false, true],
            ),
            (
                "waiting",
                chat("s:1", "waiting"),
                [false, false, false, true],
            ),
            (
                "terminal",
                with(&|r| r["where"] = json!("terminal")),
                [false, false, false, true],
            ),
            (
                "run",
                with(&|r| r["where"] = json!("run")),
                [false, false, false, true],
            ),
            (
                // a tab's chat keeps a dot set by hand while the tab is open
                "tab only",
                with(&|r| r["tab"] = json!(true)),
                [false, false, false, false],
            ),
            (
                "recent",
                with(&|r| r["kind"] = json!("recent")),
                [true, false, false, false],
            ),
            (
                "job",
                with(&|r| r["kind"] = json!("job")),
                [true, true, false, true],
            ),
            (
                "job, no session",
                with(&|r| {
                    r["kind"] = json!("job");
                    r["sessionId"] = json!("");
                }),
                [true, true, true, true],
            ),
            (
                "no folder",
                with(&|r| r["cwd"] = json!("")),
                [false, false, true, false],
            ),
            (
                "not claude",
                with(&|r| r["provider"] = json!("codex")),
                [false, false, true, true],
            ),
            (
                // a Codex chat's ended job: Open brings its watch tab
                // forward, and nothing of it is archived
                "codex watch tab",
                with(&|r| {
                    r["provider"] = json!("codex");
                    r["watchJob"] = json!("wd1");
                    r["tab"] = json!(true);
                }),
                [false, false, false, true],
            ),
        ];
        for (what, row, grey) in cases {
            let items = row_menu(&row);
            for (i, (idx, g)) in [0, 1, 2, 4].into_iter().zip(grey).enumerate() {
                let it = &items[idx];
                assert_eq!(it.grayed, g, "{what}: {}", it.name);
                if g {
                    assert!(
                        it.verb.is_empty() && it.sub.is_empty() && !it.tip.is_empty(),
                        "{what}: {} is greyed bare, with its reason",
                        it.name
                    );
                } else {
                    assert!(!it.verb.is_empty() || !it.sub.is_empty(), "{what} {i}");
                }
            }
        }
        // a waiting or busy chat may be snoozed, but not archived
        let busy = row_menu(&chat("s:1", "busy"));
        assert!(!busy[1].grayed && busy[4].grayed);
        // the tip names the cause: a job that has a session is a job, not a
        // chat without one
        let job = row_menu(&with(&|r| r["kind"] = json!("job")));
        assert_eq!(job[1].tip, "A job is not snoozed - only a chat");
        assert_eq!(job[4].tip, "A job is not archived - only a Claude chat");
        let bare = row_menu(&with(&|r| r["sessionId"] = json!("")));
        assert!(
            bare[1].tip.ends_with("this one has no session"),
            "{}",
            bare[1].tip
        );
        assert!(
            bare[4].tip.ends_with("this one has no session"),
            "{}",
            bare[4].tip
        );
        let other = row_menu(&with(&|r| r["provider"] = json!("codex")));
        assert_eq!(other[4].tip, "Only a Claude chat is archived");
    }

    /// The Snoozed submenu is absent with none snoozed; with some it holds
    /// each by its title and when it wakes, a pick sending `unsnooze`.
    #[test]
    fn the_tray_lists_the_snoozed_chats_to_wake() {
        let mut m = menu_in(None);
        assert!(!menu_spec(&m).iter().any(|i| i.name == "snoozed"));
        let at = |d, h, mi| {
            use chrono::TimeZone as _;
            chrono::Local
                .with_ymd_and_hms(2026, 11, d, h, mi, 0)
                .single()
                .unwrap()
        };
        let snoozed = [
            json!({"sessionId": "aaa", "title": "Fix the build", "until": at(5, 14, 5).timestamp_millis()}),
            json!({"sessionId": "bbb", "title": "Tidy", "until": at(6, 8, 0).timestamp_millis()}),
        ];
        let list: Vec<&Value> = snoozed.iter().collect();
        m.snoozed = &list;
        // against the 5th, 9:00 (this PC's): the second wakes the next day
        m.now_ms = at(5, 9, 0).timestamp_millis();
        let items = menu_spec(&m);
        let head = items.iter().find(|i| i.name == "snoozed").unwrap();
        assert_eq!(
            (head.text.as_str(), head.verb.as_str()),
            ("Snoozed (2)", "")
        );
        let told = |sub: &Item| -> Vec<(&'static str, String, String)> {
            sub.sub
                .iter()
                .map(|i| (i.name, i.text.clone(), i.verb.clone()))
                .collect()
        };
        let want = [
            ("unsnooze", "Fix the build - until 14:05", "unsnooze s:aaa"),
            ("unsnooze", "Tidy - until tomorrow 08:00", "unsnooze s:bbb"),
        ]
        .map(|(a, b, c)| (a, b.to_string(), c.to_string()));
        assert_eq!(told(head), want);
        // and pinned to a zone of no offset, whatever this PC's
        let utc = |ms| {
            chrono::DateTime::from_timestamp_millis(ms)
                .unwrap()
                .naive_utc()
        };
        let at_utc = |d, h, mi| {
            chrono::NaiveDate::from_ymd_opt(2026, 11, d)
                .unwrap()
                .and_hms_opt(h, mi, 0)
                .unwrap()
                .and_utc()
                .timestamp_millis()
        };
        let snoozed = [
            json!({"sessionId": "aaa", "title": "Fix the build", "until": at_utc(5, 14, 5)}),
            json!({"sessionId": "bbb", "title": "Tidy", "until": at_utc(6, 8, 0)}),
        ];
        let list: Vec<&Value> = snoozed.iter().collect();
        let sub = snoozed_menu(&list, at_utc(5, 9, 0), &utc);
        assert_eq!(told(&sub), want);
        assert_eq!(sub.sub.len(), head.sub.len());
    }

    #[test]
    fn a_hotkey_keeps_its_keys_in_global_hotkeys_names() {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        let read = |text: &str| global_key(&model::parse_hotkey(text).unwrap().unwrap()).unwrap();
        let all = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT;
        assert_eq!(read("Ctrl+Alt+Shift+O"), HotKey::new(Some(all), Code::KeyO));
        let win = HotKey::new(Some(Modifiers::META), Code::Digit0);
        assert_eq!(read("Win+0"), win);
        assert_eq!(read("Alt+F1"), HotKey::new(Some(Modifiers::ALT), Code::F1));
        assert_eq!(
            read("Alt+F24"),
            HotKey::new(Some(Modifiers::ALT), Code::F24)
        );
        // the card's keys: no modifier at all
        for (_, vk) in CARD_KEYS {
            let k = model::Hotkey {
                mods: 0,
                vk,
                text: String::new(),
            };
            assert!(global_key(&k).is_some_and(|k| k.mods.is_empty()), "{vk:#x}");
        }
        let escape = model::Hotkey {
            mods: 2,
            vk: 0x1B,
            text: String::new(),
        };
        assert_eq!(global_key(&escape), None);
    }
}
