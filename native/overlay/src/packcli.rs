// The overlay exe as a command line for skin packs as .zip files
// (docs/skin-pack.md, "A pack as a .zip"): `--skin-import`, `--skin-export`,
// `--skin-get` (an offered pack, packget.rs), `--skin-remove` and `--skin-list`, and for the desk device's `--skin-device` ("The device
// pack"), each ending in one JSON line on stdout and an exit code. The panel runs it as a child with `--pick` (the Open and Save
// windows are picker.rs's), and the VS Code extension runs it with the
// paths it asked for itself. All zip work stays out of the long-running
// panel this way.
//
// The words of the answer that came from a zip are cut and cleaned here
// once more ([packzip::clean]) before they are printed.

use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::device::pack;
use crate::packget::{self, Offer};
use crate::packzip::{self, Exists, Exported, Fail, Imported, clean};
use crate::skin;

/// The page that says what a pack holds, offered with a refusal that help
/// can fix.
pub const FORMAT_URL: &str =
    "https://github.com/phal40lax78/cyberdeck-mk5/blob/main/docs/skin-pack.md";

// Deferred: DEFERRED.md "Skin pack zips: no validate-only run"
pub const USAGE: &str = "usage: chatq-overlay --skin-import <data> (<zip> [--replace] | --pick) | --skin-export <data> <id> (<zip> | --pick) | --skin-get <data> <id> | --skin-remove <data> <id> --pick | --skin-list <data> | --skin-device <data> <id> <out.cqs>";

const IMPORT_REFUSED: &str = "Mk.5 - skin pack not imported";
const EXPORT_REFUSED: &str = "Mk.5 - skin pack not exported";
const REPLACE_TITLE: &str = "Mk.5 - replace a skin pack";
const REMOVE_TITLE: &str = "Mk.5 - remove a skin pack";
const REMOVE_REFUSED: &str = "Mk.5 - skin pack not removed";

/// Whatever asks the user in a `--pick` run: the two pickers and two boxes
/// ([picker::Picker](picker.rs)).
pub trait Ui {
    /// The .zip to import, None if the user cancelled, or the window's
    /// error code where it could not be shown.
    fn open(&mut self, title: &str) -> Result<Option<PathBuf>, String>;
    /// Where to save `name`, None if the user cancelled, or the window's
    /// error code where it could not be shown.
    fn save(&mut self, title: &str, name: &str) -> Result<Option<PathBuf>, String>;
    /// A Yes/No question, default No.
    fn ask(&mut self, title: &str, text: &str) -> bool;
    /// A refusal; with `help` it offers the format page too.
    fn tell(&mut self, title: &str, text: &str, help: bool);
}

/// No window to ask in: nothing is picked, nothing is replaced.
pub struct NoUi;

impl Ui for NoUi {
    fn open(&mut self, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    fn save(&mut self, _: &str, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    fn ask(&mut self, _: &str, _: &str) -> bool {
        false
    }
    fn tell(&mut self, _: &str, _: &str, _: bool) {}
}

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    matches!(
        argv.first().and_then(|a| a.to_str()),
        Some(
            "--skin-import"
                | "--skin-export"
                | "--skin-get"
                | "--skin-remove"
                | "--skin-list"
                | "--skin-device"
        )
    )
}

/// The run: the JSON answer and the exit code (0 done, 1 refused, 2 usage,
/// 3 a pack with that id is there and `--replace` was not given, 4 the user
/// cancelled).
pub fn run(argv: &[OsString], ui: &mut dyn Ui, now: DateTime<Utc>) -> (Value, i32) {
    let words: Vec<Option<&str>> = argv.iter().map(|a| a.to_str()).collect();
    let path = |i: usize| Path::new(&argv[i]);
    match words.as_slice() {
        [Some("--skin-import"), _, Some("--pick")] => import(path(1), None, false, ui, now),
        [Some("--skin-import"), _, _] => import(path(1), Some(path(2)), false, ui, now),
        [Some("--skin-import"), _, _, Some("--replace")] => {
            import(path(1), Some(path(2)), true, ui, now)
        }
        [Some("--skin-export"), _, Some(id), Some("--pick")] => export(path(1), id, None, ui),
        [Some("--skin-export"), _, Some(id), _] => export(path(1), id, Some(path(3)), ui),
        [Some("--skin-get"), _, Some(id)] if packget::offer(id).is_some() => {
            get(path(1), packget::offer(id).unwrap(), now)
        }
        [Some("--skin-remove"), _, Some(id), Some("--pick")] => remove(path(1), id, ui, now),
        [Some("--skin-list"), _] => list(path(1)),
        [Some("--skin-device"), _, Some(id), _] => device(path(1), id, path(3)),
        _ => (
            json!({"ok": false, "op": "usage", "outcome": "usage", "error": USAGE}),
            2,
        ),
    }
}

/// `run` for the real exe: the pickers when `--pick` is the last word,
/// the answer printed as its one line. The exit code is the caller's.
pub fn main(argv: &[OsString]) -> i32 {
    let pick = argv.len() >= 3 && argv.last().is_some_and(|a| a == "--pick");
    let now = Utc::now();
    let (answer, code) = if pick {
        run(argv, &mut crate::picker::Picker::new(), now)
    } else {
        run(argv, &mut NoUi, now)
    };
    println!("{answer}");
    code
}

/// A path as the texts show it, this system's separator between folders.
fn shown(p: &Path) -> String {
    let text = p.display().to_string();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text
    }
}

fn cancelled(op: &str) -> (Value, i32) {
    (json!({"ok": false, "op": op, "outcome": "cancelled"}), 4)
}

/// A refusal. `shown` says a box already told the user (`--pick`).
fn refused(op: &str, text: &str, help: bool, shown: bool) -> (Value, i32) {
    (
        json!({
            "ok": false, "op": op, "outcome": "refused",
            "error": text, "help": help, "shown": shown,
        }),
        1,
    )
}

/// The Open or Save window could not be shown (`code` is Windows' error
/// code, as the Ui says it): a refusal, so the panel says so and does not
/// take it for a cancel. No box of ours told the user.
fn window_failed(op: &str, window: &str, code: &str) -> (Value, i32) {
    refused(
        op,
        &format!("The {window} window could not be shown (error {code})."),
        false,
        false,
    )
}

/// The replace box's words (Exists wears the zip's text, cleaned again).
fn replace_text(e: &Exists, skins: &str) -> String {
    let version = |v: &str| {
        if v.is_empty() {
            "(no version)".to_string()
        } else {
            clean(v, 120)
        }
    };
    let same = if !e.version.is_empty() && e.version == e.old_version {
        " - the same version"
    } else {
        ""
    };
    format!(
        "A skin pack with the id \"{}\" is there already. Replace it?\n\nNow: \"{}\" {}\nZip: \"{}\" {}{}\n\nThe one there now is kept in {skins}{MAIN_SEPARATOR}.replaced{MAIN_SEPARATOR}.",
        clean(&e.id, 120),
        clean(&e.old_name, 120),
        version(&e.old_version),
        clean(&e.name, 120),
        version(&e.version),
        same,
    )
}

/// An import's answer, its text cut and cleaned: 20 notes of up to 300
/// characters, and how many there were.
fn imported_json(i: &Imported, overlay: &str) -> Value {
    json!({
        "ok": true, "op": "import", "outcome": "imported",
        "id": clean(&i.id, 120),
        "name": clean(&i.name, 120),
        "version": clean(&i.version, 120),
        "replaced": i.replaced,
        "skipped": i.skipped.iter().take(20).map(|s| clean(s, 120)).collect::<Vec<_>>(),
        "skippedCount": i.skipped_count,
        "notes": i.notes.iter().take(20).map(|n| clean(n, 300)).collect::<Vec<_>>(),
        "notesCount": i.notes.len(),
        "overlay": overlay,
    })
}

fn exported_json(x: &Exported, from: &str, zip: &Path) -> Value {
    json!({
        "ok": true, "op": "export", "outcome": "exported",
        "from": clean(from, 120),
        "id": clean(&x.id, 120),
        "name": clean(&x.name, 120),
        "version": clean(&x.version, 120),
        "zip": zip.display().to_string(),
        "files": x.files,
        "starter": x.starter,
    })
}

fn import(
    data: &Path,
    zip: Option<&Path>,
    replace: bool,
    ui: &mut dyn Ui,
    now: DateTime<Utc>,
) -> (Value, i32) {
    let pick = zip.is_none();
    let zip = match zip {
        Some(z) => z.to_path_buf(),
        None => match ui.open("Import a skin pack") {
            Ok(Some(z)) => z,
            Ok(None) => return cancelled("import"),
            Err(code) => return window_failed("import", "Open", &code),
        },
    };
    let skins = shown(&data.join("skins"));
    let mut ask = |e: &Exists| {
        if pick {
            ui.ask(REPLACE_TITLE, &replace_text(e, &skins))
        } else {
            replace
        }
    };
    match packzip::import(data, &zip, &mut ask, now) {
        Ok(i) => {
            let overlay = if pick {
                "none"
            } else {
                tell_overlay(data, &i.id, now)
            };
            (imported_json(&i, overlay), 0)
        }
        // in a pick run the user said no; otherwise --replace was not given
        Err(Fail::Kept(_)) if pick => cancelled("import"),
        Err(Fail::Kept(e)) => (
            json!({
                "ok": false, "op": "import", "outcome": "exists",
                "id": clean(&e.id, 120),
                "name": clean(&e.name, 120),
                "version": clean(&e.version, 120),
                "oldName": clean(&e.old_name, 120),
                "oldVersion": clean(&e.old_version, 120),
            }),
            3,
        ),
        Err(Fail::Refused { text, help }) => {
            if pick {
                ui.tell(IMPORT_REFUSED, &text, help);
            }
            refused("import", &text, help, pick)
        }
    }
}

/// The offered pack downloaded and taken in, for the Settings window, which
/// says the answer and tells the overlay itself. It replaces only a pack
/// that is older than the offer, or does not load.
fn get(data: &Path, o: &Offer, now: DateTime<Utc>) -> (Value, i32) {
    let zip = match packget::fetch(data, o) {
        Ok(z) => z,
        Err(why) => return refused("download", &why, false, false),
    };
    // asked only of a folder that holds a pack's files alone
    let mut replace = |_: &Exists| skin::scan(data).iter().any(|p| packget::older(o, p));
    match packzip::import(data, zip.path(), &mut replace, now) {
        Ok(i) => (imported_json(&i, "none"), 0),
        Err(Fail::Kept(e)) => refused(
            "download",
            &format!("A pack with the id {} is there already.", clean(&e.id, 120)),
            false,
            false,
        ),
        Err(Fail::Refused { text, help }) => refused("download", &text, help, false),
    }
}

/// The pack `id` out of data/skins/ on a Yes, kept in `.replaced`.
fn remove(data: &Path, id: &str, ui: &mut dyn Ui, now: DateTime<Utc>) -> (Value, i32) {
    let name = skin::scan(data)
        .into_iter()
        .find(|p| p.id == id && id != skin::DEFAULT)
        .map(|p| clean(&p.name, 120));
    // one that is not there is refused below, with nothing asked
    if let Some(name) = &name {
        let kept = shown(&data.join("skins").join(".replaced"));
        let text = format!("Remove \"{name}\"?\n\nIts folder moves to {kept}{MAIN_SEPARATOR}.");
        if !ui.ask(REMOVE_TITLE, &text) {
            return cancelled("remove");
        }
    }
    let done = match &name {
        Some(_) => packzip::remove(data, id, now),
        None => Err(Fail::Refused {
            text: format!("There is no pack \"{}\" to remove.", clean(id, 120)),
            help: false,
        }),
    };
    match done {
        Ok(kept) => (
            json!({
                "ok": true, "op": "remove", "outcome": "removed",
                "id": clean(id, 120), "name": name, "kept": kept,
            }),
            0,
        ),
        // remove never asks about another pack, so this is not reached
        Err(Fail::Kept(_)) => cancelled("remove"),
        Err(Fail::Refused { text, help }) => {
            ui.tell(REMOVE_REFUSED, &text, help);
            refused("remove", &text, help, true)
        }
    }
}

fn export(data: &Path, id: &str, zip: Option<&Path>, ui: &mut dyn Ui) -> (Value, i32) {
    let pick = zip.is_none();
    let zip = match zip {
        Some(z) => z.to_path_buf(),
        None => {
            let (title, name) = if id == skin::DEFAULT {
                (
                    "Export Default as a new pack".to_string(),
                    "my-pack.zip".to_string(),
                )
            } else if let Some(p) = skin::scan(data).into_iter().find(|p| p.id == id) {
                (
                    format!("Export {} as a .zip", clean(&p.name, 120)),
                    packzip::save_name(&p.id, &p.version),
                )
            } else {
                // export says there is no such pack once a place is picked
                let id = clean(id, 64);
                (
                    format!("Export {id} as a .zip"),
                    packzip::save_name(&id, ""),
                )
            };
            match ui.save(&title, &name) {
                Ok(Some(z)) => z,
                Ok(None) => return cancelled("export"),
                Err(code) => return window_failed("export", "Save", &code),
            }
        }
    };
    match packzip::export(data, id, &zip) {
        Ok(x) => (exported_json(&x, id, &zip), 0),
        // export never asks, so this is not reached
        Err(Fail::Kept(_)) => cancelled("export"),
        Err(Fail::Refused { text, help }) => {
            if pick {
                ui.tell(EXPORT_REFUSED, &text, help);
            }
            refused("export", &text, help, pick)
        }
    }
}

/// The pack `id` as the desk device's `.cqs` at `out`, written beside it
/// first and renamed over, so `out` is never half a file.
fn device(data: &Path, id: &str, out: &Path) -> (Value, i32) {
    let no = |say: String| (json!({"ok": false, "say": say}), 1);
    let pack = match pack::build(data, id) {
        Ok(p) => p,
        Err(say) => return no(say),
    };
    let mut tmp = out.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if let Err(e) = std::fs::write(&tmp, &pack.bytes).and_then(|()| std::fs::rename(&tmp, out)) {
        let _ = std::fs::remove_file(&tmp);
        return no(format!("{} cannot be written: {e}.", shown(out)));
    }
    (
        json!({
            "ok": true,
            "id": pack.id,
            "src": pack.src,
            "frames": pack.frames,
            "bytes": pack.bytes.len(),
            "moods": pack.moods(),
        }),
        0,
    )
}

/// Every pack in skin::scan order, Default first with the file name a
/// starter would be saved under.
fn list(data: &Path) -> (Value, i32) {
    let packs: Vec<Value> = skin::scan(data)
        .iter()
        .map(|p| {
            let starter = p.id == skin::DEFAULT;
            json!({
                "id": clean(&p.id, 120),
                "name": clean(&p.name, 120),
                "version": clean(&p.version, 120),
                "broken": p.broken.as_ref().map(|e| clean(&e.to_string(), 300)).unwrap_or_default(),
                "file": if starter { "my-pack.zip".to_string() } else { packzip::save_name(&p.id, &p.version) },
                "starter": starter,
            })
        })
        .collect();
    (
        json!({"ok": true, "op": "list", "outcome": "listed", "packs": packs}),
        0,
    )
}

/// Whether an overlay runs on a data folder, and whether it is this
/// version's: overlay.lock held, and overlay.json's version ours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Overlay {
    On,
    #[default]
    Off,
    /// one of another version runs
    Other,
}

pub(crate) fn overlay_state(data: &Path) -> Overlay {
    if !chatq_core::fsx::lock_held(&data.join("overlay.lock")) {
        return Overlay::Off;
    }
    let version = std::fs::read(data.join("overlay.json"))
        .ok()
        .and_then(|b| {
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
            serde_json::from_slice::<Value>(b).ok()
        })
        .and_then(|v| v.get("version")?.as_str().map(str::to_string));
    if version.as_deref() == Some(env!("CARGO_PKG_VERSION")) {
        Overlay::On
    } else {
        Overlay::Other
    }
}

/// Tells a running overlay of the new pack: `skin <id>` in overlay-cmd,
/// when the overlay's lock is held and the overlay is this very version
/// (an older one drops a verb it does not know). `told`, `off` (no overlay
/// running) or `old`.
fn tell_overlay(data: &Path, id: &str, now: DateTime<Utc>) -> &'static str {
    match overlay_state(data) {
        Overlay::Off => return "off",
        Overlay::Other => return "old",
        Overlay::On => {}
    }
    let line = format!("{} skin {id}\n", now.format("%Y-%m-%dT%H:%M:%S%.6fZ"));
    match chatq_core::fsx::append(&data.join("overlay-cmd"), &line) {
        Ok(()) => "told",
        Err(_) => "old",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 2, 3, 4, 5).unwrap()
    }

    /// A folder of its own for one test, beside the test exe (as
    /// packzip.rs's tests), emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("packcli-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn argv(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    fn cli(a: &[&str]) -> (Value, i32) {
        run(&argv(a), &mut NoUi, now())
    }

    fn s(p: &Path) -> &str {
        p.to_str().unwrap()
    }

    /// A data folder, and a pack's .zip in a folder beside it: Default's
    /// starter, whose id is the file's name.
    fn with_zip(name: &str, file: &str) -> (PathBuf, PathBuf) {
        let root = scratch(name);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let zips = root.join("zips");
        std::fs::create_dir_all(&zips).unwrap();
        let zip = zips.join(file);
        packzip::export(&data, "default", &zip).unwrap();
        (data, zip)
    }

    /// An offered pack comes in as an import does and leaves no .zip; one
    /// that is there already is not touched.
    #[test]
    fn get_takes_an_offered_pack_in_once() {
        use crate::packget::{
            OFFERS,
            tests::{kept, serve},
        };
        let data = scratch("get").join("data");
        // what a download cut off left is gone after the next
        std::fs::create_dir_all(data.join("skins")).unwrap();
        std::fs::write(data.join("skins/.get-ferris.zip"), "half").unwrap();
        let offer = || Offer {
            url: serve("200 OK", kept(&OFFERS[0])),
            ..OFFERS[0]
        };
        let (v, code) = get(&data, &offer(), now());
        assert_eq!((code, v["outcome"].as_str()), (0, Some("imported")), "{v}");
        assert_eq!((&v["id"], &v["name"]), (&json!("ferris"), &json!("Ferris")));
        assert_eq!(
            (&v["skippedCount"], &v["notesCount"]),
            (&json!(0), &json!(0))
        );
        // the face the exe has for the offer is the pack's own
        let face = skin::load(&data, "ferris").unwrap().tray_png().unwrap();
        assert_eq!(&*face.bytes().unwrap(), OFFERS[0].face);
        let left = || {
            let mut n: Vec<String> = std::fs::read_dir(data.join("skins"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            n.sort();
            n
        };
        assert_eq!(left(), [".lock", "ferris"]);
        let (v, code) = get(&data, &offer(), now());
        assert_eq!((code, v["outcome"].as_str()), (1, Some("refused")), "{v}");
        assert_eq!(v["error"], "A pack with the id ferris is there already.");
        assert_eq!(left(), [".lock", "ferris"]);
    }

    /// A download replaces a pack of its id that is older, or does not load,
    /// and keeps it; a newer one and an author's working folder stay.
    #[test]
    fn get_updates_an_older_pack_and_no_other() {
        use crate::packget::{
            OFFERS,
            tests::{kept, serve},
        };
        let data = scratch("get-update").join("data");
        std::fs::create_dir_all(&data).unwrap();
        let offer = || Offer {
            url: serve("200 OK", kept(&OFFERS[0])),
            ..OFFERS[0]
        };
        assert_eq!(get(&data, &offer(), now()).1, 0);
        let manifest = data.join("skins/ferris/skin.json");
        let whole = std::fs::read_to_string(&manifest).unwrap();
        let at = |version: &str| whole.replace("\"1.1.0\"", &format!("\"{version}\""));
        assert_ne!(at("1.0.0"), whole);
        // an older one, and one that does not load
        for there in [at("1.0.0"), "{".to_string()] {
            std::fs::write(&manifest, &there).unwrap();
            let (v, code) = get(&data, &offer(), now());
            assert_eq!(
                (code, v["outcome"].as_str(), v["version"].as_str()),
                (0, Some("imported"), Some("1.1.0")),
                "{v}"
            );
            let old = data.join("skins").join(v["replaced"].as_str().unwrap());
            assert_eq!(
                std::fs::read_to_string(old.join("skin.json")).unwrap(),
                there
            );
        }
        std::fs::write(&manifest, at("1.2.0")).unwrap();
        let (v, code) = get(&data, &offer(), now());
        assert_eq!(code, 1, "{v}");
        assert_eq!(v["error"], "A pack with the id ferris is there already.");
        assert_eq!(std::fs::read_to_string(&manifest).unwrap(), at("1.2.0"));
        // older, but with a file that is no pack's
        std::fs::write(&manifest, at("1.0.0")).unwrap();
        std::fs::write(data.join("skins/ferris/art.psd"), "x").unwrap();
        let (v, code) = get(&data, &offer(), now());
        assert_eq!(code, 1, "{v}");
        assert!(v["error"].as_str().unwrap().contains("art.psd"), "{v}");
        assert_eq!(std::fs::read_to_string(&manifest).unwrap(), at("1.0.0"));
    }

    /// A Ui that answers as scripted and writes down what it was asked.
    #[derive(Default)]
    struct Script {
        open: Option<PathBuf>,
        save: Option<PathBuf>,
        /// the error code both pickers answer with, where set
        fail: Option<String>,
        yes: bool,
        opened: usize,
        saved: Vec<(String, String)>,
        asked: Vec<(String, String)>,
        told: Vec<(String, String, bool)>,
    }

    impl Ui for Script {
        fn open(&mut self, _: &str) -> Result<Option<PathBuf>, String> {
            self.opened += 1;
            self.fail.clone().map_or(Ok(self.open.clone()), Err)
        }
        fn save(&mut self, title: &str, name: &str) -> Result<Option<PathBuf>, String> {
            self.saved.push((title.into(), name.into()));
            self.fail.clone().map_or(Ok(self.save.clone()), Err)
        }
        fn ask(&mut self, title: &str, text: &str) -> bool {
            self.asked.push((title.into(), text.into()));
            self.yes
        }
        fn tell(&mut self, title: &str, text: &str, help: bool) {
            self.told.push((title.into(), text.into(), help));
        }
    }

    #[test]
    fn usage_is_exit_2_with_the_usage_line() {
        for a in [
            &[][..],
            &["--skin-import"],
            &["--skin-import", "d"],
            &["--skin-import", "d", "z", "--again"],
            &["--skin-export", "d", "x"],
            &["--skin-get", "d"],
            &["--skin-get", "d", "zed"],
            &["--skin-remove", "d", "zed"],
            &["--skin-list"],
            &["--skin-list", "d", "x"],
            &["--skin-device", "d", "x"],
            &["--skin-device", "d", "x", "o", "more"],
        ] {
            let (v, code) = cli(a);
            assert_eq!(code, 2, "{a:?}");
            assert_eq!(v["outcome"], "usage");
            assert_eq!(v["op"], "usage");
            assert_eq!(v["ok"], false);
            assert_eq!(v["error"], USAGE);
        }
        assert!(wants(&argv(&["--skin-list", "d"])));
        assert!(wants(&argv(&["--skin-import"])));
        assert!(wants(&argv(&["--skin-get"])));
        assert!(wants(&argv(&["--skin-remove"])));
        assert!(wants(&argv(&["--skin-device", "d"])));
        assert!(!wants(&argv(&["--sums"])));
        assert!(!wants(&[]));
    }

    // a pack is encoded on Windows alone (device/pack.rs, wic)
    #[cfg(windows)]
    #[test]
    fn skin_device_writes_the_cqs_or_says_why_not() {
        let data = scratch("device").join("data");
        std::fs::create_dir_all(&data).unwrap();
        let out = data.join("default.cqs");
        std::fs::write(&out, "the one before").unwrap();
        let (v, code) = cli(&["--skin-device", s(&data), "default", s(&out)]);
        assert_eq!(code, 0, "{v}");
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[..4], b"CQSK");
        assert_eq!(v["ok"], true);
        assert_eq!(v["id"], "default");
        assert_eq!(v["src"].as_str().unwrap().len(), 16);
        assert_eq!(v["frames"], 168);
        assert_eq!(v["bytes"], bytes.len());
        assert_eq!(v["moods"].as_array().unwrap().len(), 7);
        assert!(!data.join("default.cqs.tmp").exists());

        let (v, code) = cli(&["--skin-device", s(&data), "nope", s(&out)]);
        assert_eq!((code, &v["ok"]), (1, &json!(false)), "{v}");
        assert!(v["say"].as_str().unwrap().contains("nope"), "{v}");
        assert_eq!(std::fs::read(&out).unwrap(), bytes, "left as it was");

        let gone = data.join("no-such-folder").join("x.cqs");
        let (v, code) = cli(&["--skin-device", s(&data), "default", s(&gone)]);
        assert_eq!(code, 1, "{v}");
        assert!(
            v["say"].as_str().unwrap().contains("cannot be written"),
            "{v}"
        );
    }

    #[test]
    fn an_existing_pack_is_exit_3_without_replace_and_0_with_it() {
        let (data, zip) = with_zip("exists", "my-pack.zip");
        let (d, z) = (s(&data), s(&zip));

        let (v, code) = cli(&["--skin-import", d, z]);
        assert_eq!(code, 0, "{v}");
        assert_eq!(v["outcome"], "imported");
        assert_eq!(v["id"], "my-pack");
        assert_eq!(v["version"], "0.1.0");
        assert_eq!(v["replaced"], "");
        assert_eq!(v["skippedCount"], 0);
        assert_eq!(v["overlay"], "off");
        assert!(data.join("skins/my-pack/skin.json").is_file());

        let (v, code) = cli(&["--skin-import", d, z]);
        assert_eq!(code, 3, "{v}");
        assert_eq!(v["outcome"], "exists");
        assert_eq!(v["ok"], false);
        assert_eq!(v["oldName"], "my-pack");
        assert_eq!(v["oldVersion"], "0.1.0");

        let (v, code) = cli(&["--skin-import", d, z, "--replace"]);
        assert_eq!(code, 0, "{v}");
        assert!(
            v["replaced"]
                .as_str()
                .unwrap()
                .starts_with(".replaced/my-pack-")
        );
        assert!(
            data.join("skins")
                .join(v["replaced"].as_str().unwrap())
                .is_dir()
        );
    }

    #[test]
    fn the_cli_tells_a_running_overlay_of_its_own_version_only() {
        let (data, zip) = with_zip("tell", "my-pack.zip");
        let (d, z) = (s(&data), s(&zip));
        let version = env!("CARGO_PKG_VERSION");

        // no overlay: no lock
        assert_eq!(tell_overlay(&data, "my-pack", now()), "off");
        let (v, _) = cli(&["--skin-import", d, z, "--replace"]);
        assert_eq!(v["overlay"], "off");
        assert!(!data.join("overlay-cmd").exists());

        // an overlay of this version holds the lock
        let held = chatq_core::fsx::try_lock(&data.join("overlay.lock")).unwrap();
        std::fs::write(
            data.join("overlay.json"),
            format!("{{\"version\":\"{version}\"}}"),
        )
        .unwrap();
        let (v, code) = cli(&["--skin-import", d, z, "--replace"]);
        assert_eq!((code, &v["overlay"]), (0, &json!("told")), "{v}");
        let cmd = std::fs::read_to_string(data.join("overlay-cmd")).unwrap();
        assert_eq!(cmd.lines().count(), 1);
        let (stamp, rest) = cmd.trim_end().split_once(' ').unwrap();
        assert_eq!(rest, "skin my-pack");
        assert_eq!(stamp, "2026-11-02T03:04:05.000000Z");

        // an older overlay, a byte-order mark in front of its file
        std::fs::write(data.join("overlay.json"), "\u{feff}{\"version\":\"0.0.1\"}").unwrap();
        assert_eq!(tell_overlay(&data, "my-pack", now()), "old");
        // no version at all
        std::fs::write(data.join("overlay.json"), "{}").unwrap();
        assert_eq!(tell_overlay(&data, "my-pack", now()), "old");
        // a byte-order mark on this version's file still reads
        std::fs::write(
            data.join("overlay.json"),
            format!("\u{feff}{{\"version\":\"{version}\"}}"),
        )
        .unwrap();
        assert_eq!(tell_overlay(&data, "my-pack", now()), "told");

        drop(held);
        assert_eq!(tell_overlay(&data, "my-pack", now()), "off");
    }

    #[test]
    fn the_pick_path_asks_through_the_ui() {
        let (data, zip) = with_zip("pick", "my-pack.zip");
        let argv = argv(&["--skin-import", s(&data), "--pick"]);

        // cancelled at the picker
        let mut ui = Script::default();
        let (v, code) = run(&argv, &mut ui, now());
        assert_eq!((code, v["outcome"].as_str()), (4, Some("cancelled")));
        assert_eq!(ui.opened, 1);
        assert!(ui.asked.is_empty() && ui.told.is_empty());

        // a new pack asks nothing, and the overlay is not told
        let mut ui = Script {
            open: Some(zip.clone()),
            ..Script::default()
        };
        let (v, code) = run(&argv, &mut ui, now());
        assert_eq!(code, 0, "{v}");
        assert_eq!(v["overlay"], "none");
        assert!(ui.asked.is_empty());

        // an old one there: asked, and No leaves it
        let mut ui = Script {
            open: Some(zip.clone()),
            ..Script::default()
        };
        let (v, code) = run(&argv, &mut ui, now());
        assert_eq!((code, v["outcome"].as_str()), (4, Some("cancelled")), "{v}");
        assert_eq!(ui.asked.len(), 1);
        assert_eq!(ui.asked[0].0, "Mk.5 - replace a skin pack");
        assert!(
            ui.asked[0]
                .1
                .contains("Now: \"my-pack\" 0.1.0\nZip: \"my-pack\" 0.1.0 - the same version")
        );
        assert!(!data.join("skins/.replaced").exists());

        // and Yes replaces it
        let mut ui = Script {
            open: Some(zip),
            yes: true,
            ..Script::default()
        };
        let (v, code) = run(&argv, &mut ui, now());
        assert_eq!(code, 0, "{v}");
        assert_eq!(v["overlay"], "none");
        assert!(v["replaced"].as_str().unwrap().starts_with(".replaced/"));
        assert_eq!(ui.asked.len(), 1);
    }

    #[test]
    fn a_removal_asks_first_and_never_takes_the_default() {
        let (data, zip) = with_zip("remove", "my-pack.zip");
        cli(&["--skin-import", s(&data), s(&zip)]);
        let there = data.join("skins/my-pack");
        let take = |id: &str, ui: &mut Script| {
            run(&argv(&["--skin-remove", s(&data), id, "--pick"]), ui, now())
        };
        let mut no = Script::default();
        let (v, code) = take("my-pack", &mut no);
        assert_eq!((code, v["outcome"].as_str()), (4, Some("cancelled")), "{v}");
        assert_eq!(no.asked[0].0, "Mk.5 - remove a skin pack");
        assert!(no.asked[0].1.starts_with("Remove \"my-pack\"?\n"));
        assert!(there.is_dir());

        let yes = || Script {
            yes: true,
            ..Script::default()
        };
        let mut ui = yes();
        let (v, code) = take("my-pack", &mut ui);
        assert_eq!((code, v["outcome"].as_str()), (0, Some("removed")), "{v}");
        assert_eq!(v["name"], "my-pack");
        assert!(!there.exists());
        assert!(
            data.join("skins")
                .join(v["kept"].as_str().unwrap())
                .is_dir()
        );
        assert!(ui.told.is_empty());

        // Default, and one that is gone: refused, with nothing asked
        for id in ["default", "my-pack"] {
            let mut ui = yes();
            let (v, code) = take(id, &mut ui);
            assert_eq!((code, v["outcome"].as_str()), (1, Some("refused")), "{v}");
            assert!(ui.asked.is_empty() && ui.told.len() == 1, "{id}");
        }
    }

    #[test]
    fn a_picker_that_fails_is_a_refusal_and_no_cancel() {
        let root = scratch("pickfail");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        for (a, op, window) in [
            (["--skin-import", s(&data), "--pick"], "import", "Open"),
            (["--skin-export", s(&data), "default"], "export", "Save"),
        ] {
            let mut ui = Script {
                fail: Some("0x3002".into()),
                ..Script::default()
            };
            let mut a = argv(&a);
            if op == "export" {
                a.push("--pick".into());
            }
            let (v, code) = run(&a, &mut ui, now());
            assert_eq!(code, 1, "{v}");
            assert_eq!(
                (&v["outcome"], &v["op"], &v["shown"], &v["help"]),
                (&json!("refused"), &json!(op), &json!(false), &json!(false))
            );
            assert_eq!(
                v["error"],
                format!("The {window} window could not be shown (error 0x3002).")
            );
            assert!(ui.told.is_empty() && ui.asked.is_empty());
        }
    }

    #[test]
    fn a_refusal_in_the_pick_path_is_shown_once_and_marked_shown() {
        let root = scratch("refused");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let junk = root.join("junk.zip");
        std::fs::write(&junk, b"this is not a zip file at all").unwrap();

        let mut ui = Script {
            open: Some(junk.clone()),
            ..Script::default()
        };
        let (v, code) = run(
            &argv(&["--skin-import", s(&data), "--pick"]),
            &mut ui,
            now(),
        );
        assert_eq!(code, 1);
        assert_eq!(v["outcome"], "refused");
        assert_eq!(v["op"], "import");
        assert_eq!(v["shown"], true);
        assert_eq!(v["help"], true);
        assert_eq!(v["error"], "This file is not a .zip, or it is damaged.");
        assert_eq!(
            ui.told,
            vec![(
                "Mk.5 - skin pack not imported".to_string(),
                "This file is not a .zip, or it is damaged.".to_string(),
                true
            )]
        );

        // without --pick nothing is shown, and the answer says so
        let mut ui = Script::default();
        let (v, code) = run(
            &argv(&["--skin-import", s(&data), s(&junk)]),
            &mut ui,
            now(),
        );
        assert_eq!((code, &v["shown"]), (1, &json!(false)));
        assert!(ui.told.is_empty());

        // an export's refusal: the box wording differs
        let mut ui = Script {
            save: Some(root.join("out.txt")),
            ..Script::default()
        };
        let (v, code) = run(
            &argv(&["--skin-export", s(&data), "nobody", "--pick"]),
            &mut ui,
            now(),
        );
        assert_eq!(
            (code, &v["op"], &v["shown"]),
            (1, &json!("export"), &json!(true))
        );
        assert_eq!(ui.told.len(), 1);
        assert_eq!(ui.told[0].0, "Mk.5 - skin pack not exported");
        assert_eq!(ui.told[0].1, "The file name must end in .zip.");
        assert!(!ui.told[0].2);
    }

    #[test]
    fn the_export_asks_for_a_place_and_names_the_answer() {
        let (data, zip) = with_zip("export", "my-pack.zip");
        let (d, z) = (s(&data), s(&zip));
        let out = zip.parent().unwrap().join("saved.zip");

        // Default: a starter named after the file
        let mut ui = Script {
            save: Some(out.clone()),
            ..Script::default()
        };
        let (v, code) = run(
            &argv(&["--skin-export", d, "default", "--pick"]),
            &mut ui,
            now(),
        );
        assert_eq!(code, 0, "{v}");
        assert_eq!(
            ui.saved,
            vec![(
                "Export Default as a new pack".to_string(),
                "my-pack.zip".to_string()
            )]
        );
        assert_eq!(v["outcome"], "exported");
        assert_eq!(v["from"], "default");
        assert_eq!(v["id"], "saved");
        assert_eq!(v["starter"], true);
        assert_eq!(v["files"], 20);
        assert_eq!(v["zip"], s(&out));

        // a pack of the user's: its name and version in the picker
        let (v, _) = cli(&["--skin-import", d, z]);
        assert_eq!(v["outcome"], "imported");
        let mut ui = Script::default();
        let (v, code) = run(
            &argv(&["--skin-export", d, "my-pack", "--pick"]),
            &mut ui,
            now(),
        );
        assert_eq!((code, v["outcome"].as_str()), (4, Some("cancelled")));
        assert_eq!(
            ui.saved,
            vec![(
                "Export my-pack as a .zip".to_string(),
                "my-pack-0.1.0.zip".to_string()
            )]
        );

        // and straight to a file, with no Ui
        let to = zip.parent().unwrap().join("again.zip");
        let (v, code) = cli(&["--skin-export", d, "my-pack", s(&to)]);
        assert_eq!(code, 0, "{v}");
        assert_eq!(
            (&v["id"], &v["starter"]),
            (&json!("my-pack"), &json!(false))
        );
        assert!(to.is_file());
    }

    #[test]
    fn the_list_gives_default_first_as_a_starter_with_save_names() {
        let (data, zip) = with_zip("list", "my-pack.zip");
        let (v, code) = cli(&["--skin-list", s(&data)]);
        assert_eq!(code, 0);
        assert_eq!(v["outcome"], "listed");
        let packs = v["packs"].as_array().unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0]["id"], "default");
        assert_eq!(packs[0]["file"], "my-pack.zip");
        assert_eq!(packs[0]["starter"], true);
        assert_eq!(packs[0]["broken"], "");

        cli(&["--skin-import", s(&data), s(&zip)]);
        // a folder that does not load is listed, with its reason
        std::fs::create_dir_all(data.join("skins/broken-one")).unwrap();
        let (v, _) = cli(&["--skin-list", s(&data)]);
        let packs = v["packs"].as_array().unwrap();
        assert_eq!(packs.len(), 3);
        assert_eq!(packs[0]["id"], "default");
        let mine = packs.iter().find(|p| p["id"] == "my-pack").unwrap();
        assert_eq!(mine["name"], "my-pack");
        assert_eq!(mine["version"], "0.1.0");
        assert_eq!(mine["file"], "my-pack-0.1.0.zip");
        assert_eq!(mine["starter"], false);
        assert_eq!(mine["broken"], "");
        let broken = packs.iter().find(|p| p["id"] == "broken-one").unwrap();
        assert_ne!(broken["broken"], "");
        assert_eq!(broken["file"], "broken-one.zip");
    }

    #[test]
    fn long_and_control_text_is_cut_and_cleaned_in_the_answer() {
        let imported = Imported {
            id: "x".into(),
            name: "Bad\nName\u{202e}evil".into(),
            version: "v".repeat(500),
            replaced: String::new(),
            skipped: (0..30).map(|i| format!("skipped\r{i}")).collect(),
            skipped_count: 30,
            notes: (0..30)
                .map(|i| format!("note {i}\n{}", "n".repeat(400)))
                .collect(),
        };
        let v = imported_json(&imported, "off");
        assert_eq!(v["name"], "Bad?Name?evil");
        assert_eq!(v["version"].as_str().unwrap().chars().count(), 123);
        assert!(v["version"].as_str().unwrap().ends_with("..."));
        assert_eq!(v["notes"].as_array().unwrap().len(), 20);
        assert_eq!(v["notesCount"], 30);
        assert_eq!(v["skipped"].as_array().unwrap().len(), 20);
        assert_eq!(v["skippedCount"], 30);
        let first = v["notes"][0].as_str().unwrap();
        assert!(first.starts_with("note 0?nnn"));
        assert_eq!(first.chars().count(), 303);
        assert_eq!(v["skipped"][0], "skipped?0");
        // the answer is one line
        assert!(!v.to_string().contains('\n'));

        // and the replace box's words
        let e = Exists {
            id: "my-pack".into(),
            name: "New".into(),
            version: String::new(),
            old_name: "Old\nOne".into(),
            old_version: "1.0".into(),
        };
        assert_eq!(
            replace_text(&e, r"C:\d\skins"),
            format!(
                "A skin pack with the id \"my-pack\" is there already. Replace it?\n\nNow: \"Old?One\" 1.0\nZip: \"New\" (no version)\n\nThe one there now is kept in C:\\d\\skins{MAIN_SEPARATOR}.replaced{MAIN_SEPARATOR}."
            )
        );
    }
}
