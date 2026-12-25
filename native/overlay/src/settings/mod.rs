// The Settings window (docs/settings-window-spec.md): one window of this exe
// for the tray's settings, the phone's alerts and Maintenance, started by
// `--settings [<page>] [<source>] [--map OLD=NEW]... [--root R]` (the one
// command line there is), one at a time (a second leaves its ask for the
// first and ends).
//
// This file is the process: the command line (3.1), the lock and the ask of a
// second (3.3, 3.4), the title and the log and exit codes (3.5, 3.6) and
// `main` (3.2), and the close rule (2.8). pages.rs is the page table and the
// sidebar made from it, view.rs the Slint window, prefs.rs General and
// Skin, shell.rs what carries a press to a page's state and the state's
// answers out, launch.rs how the
// panel's menu and the console's chip start the window.
//
// Its pages are General and Skin (prefs.rs), Desk device (device.rs), the Phone alerts pages
// (phone/page.rs and the model beside it do what they decide) and the
// Maintenance pages (maint/pages.rs).
//
// Test seams, none of them real input: CHATQ_NOFRONT (the window never asks
// for the front), CHATQ_CLOAK (it is drawn and never seen),
// CHATQ_SETTINGS_NO_WINDOW (the backend fails, as a machine with no display
// would, before any lock is taken), CHATQ_SETTINGS_START=<file> (launch.rs:
// the command line is written there and no process starts) and
// CHATQ_SETTINGS_DRIVE=<file> (shell/drive.rs: lines acted on through
// Slint's own events and callbacks; the grammar is phone/drive.rs).

pub mod device;
pub mod launch;
pub mod pages;
pub mod prefs;
pub mod shell;
pub mod view;

use std::fs::File;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use chatq_overlay_collect::host::console::{SETTINGS_TITLE, SETTINGS_TITLE_CM};
use serde_json::{Value, json};

use crate::maint::env::Env;
use crate::maint::pages::State;
use crate::maint::setup::import;
use crate::maint::{root, work};
use pages::PageId;

/// The window's title: the flavour's name, then Settings. Fixed: it never
/// changes with the page, so a restore by title keeps working.
pub fn title() -> &'static str {
    if crate::app::PANEL_ONLY {
        SETTINGS_TITLE_CM
    } else {
        SETTINGS_TITLE
    }
}

/// The title the Maintenance window of an older exe had, for the restore of
/// a window left open across an update.
fn old_title() -> &'static str {
    if crate::app::PANEL_ONLY {
        "Chat Manager - Maintenance"
    } else {
        "Cyberdeck Mk.5 - Maintenance"
    }
}

// ---- the window's command line (3.1) ---------------------------------------

/// `--settings [<page>] [<source>] [--map OLD=NEW]... [--root <R>]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// the page asked for; none is "come forward, keep the page", and a
    /// fresh window starts on the first page
    pub page: Option<PageId>,
    pub source: Option<PathBuf>,
    pub maps: Vec<(String, String)>,
    /// what is wrong with a `--map` given, for the Import part to say
    pub map_error: Option<String>,
    pub root: Option<PathBuf>,
}

/// The source as the path it names: Import.cmd gives `"%~dp0."`, which ends
/// in `\.`; the components drop it (and a doubled separator) without asking
/// the disk.
fn normal(path: &str) -> PathBuf {
    let p: PathBuf = Path::new(path)
        .components()
        .filter(|c| *c != Component::CurDir)
        .collect();
    if p.as_os_str().is_empty() {
        PathBuf::from(path)
    } else {
        p
    }
}

/// `Some` when the first argument is `--settings`: the window's process (main
/// dispatches it before any other mode). Both `--map OLD=NEW` and
/// `--map=OLD=NEW`, and `--root R` and `--root=R`, are read, as Import.cmd
/// passes its own arguments after the source. There is no other spelling.
pub fn args<I: IntoIterator<Item = String>>(argv: I) -> Option<Args> {
    let mut it = argv.into_iter();
    if it.next()?.as_str() != "--settings" {
        return None;
    }
    let mut a = Args::default();
    let mut words: Vec<String> = Vec::new();
    fn map_value(a: &mut Args, v: &str) {
        match import::parse_map(v) {
            Ok(m) => a.maps.push(m),
            Err(e) => a.map_error = Some(e),
        }
    }
    while let Some(arg) = it.next() {
        if arg == "--map" {
            match it.next() {
                Some(v) => map_value(&mut a, &v),
                None => a.map_error = Some(import::MAP_USAGE.to_string()),
            }
        } else if let Some(v) = arg.strip_prefix("--map=") {
            map_value(&mut a, v);
        } else if arg == "--root" {
            a.root = it.next().map(|v| normal(&v));
        } else if let Some(v) = arg.strip_prefix("--root=") {
            a.root = Some(normal(v));
        } else if !arg.starts_with("--") {
            words.push(arg);
        }
    }
    // the first word is the page when it names one, and the next the source;
    // a first word that is none is the source, which only Import can take
    let mut words = words.into_iter();
    let first = words.next();
    match first.as_deref().and_then(PageId::parse) {
        Some(p) => {
            a.page = Some(p);
            a.source = words.next().map(|s| normal(&s));
        }
        None => {
            if let Some(source) = first {
                a.page = Some(PageId::Import);
                a.source = Some(normal(&source));
            }
        }
    }
    Some(a)
}

// ---- one window, and the ask of a second (3.3, 3.4) -------------------------

/// What a second `--settings` asks of the window that holds the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// none: come forward and keep the page
    pub page: Option<PageId>,
    pub source: Option<PathBuf>,
    /// ISO time with milliseconds: a new one is a new ask
    pub at: String,
}

/// One Settings window: a second start asks.
pub fn lock_path(setup: &Path) -> PathBuf {
    setup.join("window.lock")
}

/// The Settings window is up, on any page: held from the first show.
pub fn up_path(setup: &Path) -> PathBuf {
    setup.join("window.up")
}

pub fn ask_path(setup: &Path) -> PathBuf {
    setup.join("window-ask")
}

pub fn now_at() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

pub fn write_ask(setup: &Path, ask: &Ask) -> std::io::Result<()> {
    let line = json!({
        "page": ask.page.map_or("", PageId::word),
        "source": ask.source.as_ref().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        "at": ask.at,
    });
    chatq_core::fsx::save_text(&ask_path(setup), &line.to_string())
}

/// The ask on disk; None for no file, a torn one or a page that is not one.
/// An empty page is an ask with none. A word of the old Maintenance window's
/// is read as it was (`{"page":"import","source":...}` from an exported
/// zip's Import.cmd).
pub fn read_ask(setup: &Path) -> Option<Ask> {
    let text = std::fs::read_to_string(ask_path(setup)).ok()?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let source = v["source"].as_str().unwrap_or("");
    let page = match v["page"].as_str()? {
        "" => None,
        word => Some(PageId::parse(word)?),
    };
    Some(Ask {
        page,
        source: (!source.is_empty()).then(|| normal(source)),
        at: v["at"].as_str()?.to_string(),
    })
}

/// The window's reading of `window-ask`, every 500 ms: an ask whose `at` is
/// not the last seen. The one on disk when the window opens is seen already,
/// so an old ask does not fire.
pub struct Asks {
    setup: PathBuf,
    seen: String,
}

impl Asks {
    pub fn new(setup: &Path) -> Asks {
        Asks {
            setup: setup.to_path_buf(),
            seen: read_ask(setup).map(|a| a.at).unwrap_or_default(),
        }
    }

    pub fn poll(&mut self) -> Option<Ask> {
        let ask = read_ask(&self.setup)?;
        if ask.at == self.seen {
            return None;
        }
        self.seen = ask.at.clone();
        Some(ask)
    }
}

pub enum Claim {
    /// this process is the window; the file holds the lock until it ends
    Window(File),
    /// another window has it: the ask is written and this process ends
    Asked,
}

/// Takes `data/setup/window.lock`, with no retry (3.3), or leaves the ask for
/// the window that has it. Err is an ask that could not be written.
pub fn claim(setup: &Path, args: &Args) -> std::io::Result<Claim> {
    std::fs::create_dir_all(setup)?;
    match crate::kit::shell::claim_lock(&lock_path(setup), 1, std::time::Duration::ZERO) {
        Some(f) => Ok(Claim::Window(f)),
        None => {
            write_ask(
                setup,
                &Ask {
                    page: args.page,
                    source: args.source.clone(),
                    at: now_at(),
                },
            )?;
            Ok(Claim::Asked)
        }
    }
}

// ---- closing (2.8) -----------------------------------------------------------

/// What the window does with a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// the window stays, and closes once what it waits for has ended
    Refused,
    /// the phone model decides (an unsaved change, a Save under 60 s, a
    /// running Test): its own `Effect::Close` ends the window
    Phone,
    Go,
}

/// What a Maintenance write that is half done says to a close.
pub const WRITING: &str = "A write is running; the window closes when it has ended.";
/// What a pack child that is out says to a close.
pub const PACK_OUT: &str = "A skin pack job is still open; the window closes when it has ended.";

/// The one close rule, on whatever page is shown: a running Maintenance
/// write or a pack import or export refuses (the window is what wears an
/// imported pack); otherwise the phone is asked, once it has had its first
/// visit (a phone that was never opened holds nothing to ask about).
pub fn close(maint: &State, pack_out: bool, phone_started: bool) -> Close {
    if maint.writing || pack_out {
        Close::Refused
    } else if phone_started {
        Close::Phone
    } else {
        Close::Go
    }
}

// ---- the process (3.2, 3.6) ---------------------------------------------------

/// Where `say` writes: `data/logs/setup.log` of the exe's own folder until
/// the root is found, then of the root's.
static LOG: Mutex<Option<PathBuf>> = Mutex::new(None);

fn log_to(path: PathBuf) {
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
}

/// One line of `setup.log` for a start or a refusal, in the shape the jobs'
/// are: `<ts>\twindow\t<what>\tin-process\t0.0s`.
fn say(what: &str) {
    let Some(log) = LOG.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    work::append(
        &log,
        &format!(
            "{}\twindow\t{what}\tin-process\t0.0s\n",
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ")
        ),
    );
}

/// The window's process: the exit code - 0 (closed, or the ask was handed to
/// the window that is open), 1 (no `Env`, no lock or ask), 64 (no root), 69
/// (no window could be made). The root is found as the verbs find it; the lock
/// is taken before any window is made.
pub fn main(args: Args) -> i32 {
    let Ok(exe) = std::env::current_exe() else {
        return 1;
    };
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    log_to(exe_dir.join("data").join("logs").join("setup.log"));
    std::panic::set_hook(Box::new(|info| say(&format!("panic: {info}"))));
    let probe = match Env::from_process(&exe_dir) {
        Ok(e) => e,
        Err(e) => {
            say(&format!("refused: {e}"));
            return 1;
        }
    };
    let root = match root::find(args.root.as_deref(), &exe, &probe.home, &probe.vscode_user) {
        Ok(r) => r,
        Err(e) => {
            say(&format!("refused: {e}"));
            return 64;
        }
    };
    let env = match Env::from_process(&root.dir) {
        Ok(e) => e,
        Err(e) => {
            say(&format!("refused: {e}"));
            return 1;
        }
    };
    log_to(env.data().join("logs").join("setup.log"));
    // the test seam of a machine with no usable display: no window, and the
    // lock never taken (the seam is for a test run alone, which sets NOFRONT)
    if crate::open::nofront()
        && std::env::var_os("CHATQ_SETTINGS_NO_WINDOW").is_some_and(|v| !v.is_empty())
    {
        say("error: no window could be made: CHATQ_SETTINGS_NO_WINDOW");
        return 69;
    }
    shell::run(env, root.by, exe, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn args_parse_page_source_maps_and_root() {
        // not the window's flag: not the window's process
        assert_eq!(args(argv(&["--host", "x"])), None);
        assert_eq!(args(argv(&[])), None);
        // a page alone
        let a = args(argv(&["--settings", "export"])).unwrap();
        assert_eq!(
            (a.page, a.source, a.maps.len()),
            (Some(PageId::Export), None, 0)
        );
        // Import.cmd's own line: the source ends in `\.`, and --map comes as
        // the one word `--map=OLD=NEW` or as two
        let a = args(argv(&[
            "--settings",
            "import",
            r"C:\Users\me\Setup\.",
            r"--map=D:\Work=C:\_Work",
            "--map",
            r"E:\old=F:\new",
            "--root",
            r"C:\Chat Manager",
        ]))
        .unwrap();
        assert_eq!(a.page, Some(PageId::Import));
        assert_eq!(a.source, Some(PathBuf::from(r"C:\Users\me\Setup")));
        assert_eq!(
            a.maps,
            [
                (r"D:\Work".to_string(), r"C:\_Work".to_string()),
                (r"E:\old".to_string(), r"F:\new".to_string())
            ]
        );
        assert_eq!(a.map_error, None);
        assert_eq!(a.root, Some(PathBuf::from(r"C:\Chat Manager")));
        // `--root=R`, the page word in any case, a source with spaces
        let a = args(argv(&[
            "--settings",
            "Import",
            r"C:\a b\c.zip",
            r"--root=C:\r",
        ]))
        .unwrap();
        assert_eq!(a.page, Some(PageId::Import));
        assert_eq!(a.source, Some(PathBuf::from(r"C:\a b\c.zip")));
        assert_eq!(a.root, Some(PathBuf::from(r"C:\r")));
        // a map without its `=` is told to the page, not dropped silently
        let a = args(argv(&["--settings", "import", "--map", "nonsense"])).unwrap();
        assert_eq!(a.map_error.as_deref(), Some(import::MAP_USAGE));
        assert!(a.maps.is_empty());
        // a first word that is no page is the source, and the page is Import
        let a = args(argv(&["--settings", r"C:\x.zip"])).unwrap();
        assert_eq!(
            (a.page, a.source),
            (Some(PageId::Import), Some(PathBuf::from(r"C:\x.zip")))
        );
        // no word at all: no page, so the window keeps its page or starts on
        // the first
        let a = args(argv(&["--settings"])).unwrap();
        assert_eq!((a.page, a.source), (None, None));
        // each page's word parses to the page; the group's head is one
        for (word, page) in [
            ("phone", PageId::Phone),
            ("phone:connections", PageId::PhoneConnections),
            ("phone:replies", PageId::PhoneReplies),
            ("phone:alerts", PageId::PhoneAlerts),
            ("setup", PageId::Setup),
            ("check", PageId::Check),
            ("history", PageId::History),
            ("maintenance", PageId::Maintenance),
        ] {
            let a = args(argv(&["--settings", word])).unwrap();
            assert_eq!(a.page, Some(page), "{word}");
        }
    }

    #[test]
    fn the_old_command_lines_are_not_the_windows() {
        for old in [
            argv(&["--maintenance", "export"]),
            argv(&["--phone", r"C:\t\data"]),
            argv(&["--maintenance"]),
        ] {
            assert_eq!(args(old), None);
        }
        // `--settings` is read only as the first word
        assert_eq!(args(argv(&["export", "--settings"])), None);
    }

    #[test]
    fn a_second_window_writes_the_ask_and_exits() {
        let setup = scratch("window", "second").join("setup");
        let first = Args {
            page: Some(PageId::Export),
            ..Args::default()
        };
        // the first takes the lock and holds it
        let held = match claim(&setup, &first).unwrap() {
            Claim::Window(f) => f,
            Claim::Asked => panic!("the first window asked"),
        };
        assert!(read_ask(&setup).is_none());
        // the second cannot, and leaves its page and source
        let second = Args {
            page: Some(PageId::Import),
            source: Some(PathBuf::from(r"C:\x\Setup")),
            ..Args::default()
        };
        assert!(matches!(claim(&setup, &second).unwrap(), Claim::Asked));
        let ask = read_ask(&setup).expect("the ask");
        assert_eq!(ask.page, Some(PageId::Import));
        assert_eq!(ask.source, Some(PathBuf::from(r"C:\x\Setup")));
        assert!(ask.at.ends_with('Z') && ask.at.contains('.'), "{}", ask.at);
        // the file says it in the spec's words: page, source (empty for none), at
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(ask_path(&setup)).unwrap()).unwrap();
        assert_eq!(raw["page"], "import");
        assert_eq!(raw["source"], r"C:\x\Setup");
        assert_eq!(raw["at"], ask.at.as_str());
        // a source-less ask writes an empty one
        let none = Args {
            page: Some(PageId::Export),
            ..Args::default()
        };
        assert!(matches!(claim(&setup, &none).unwrap(), Claim::Asked));
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(ask_path(&setup)).unwrap()).unwrap();
        assert_eq!(
            (raw["page"].as_str(), raw["source"].as_str()),
            (Some("export"), Some(""))
        );
        // a start that names no page asks to come forward, with an empty page
        assert!(matches!(
            claim(&setup, &Args::default()).unwrap(),
            Claim::Asked
        ));
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(ask_path(&setup)).unwrap()).unwrap();
        assert_eq!(raw["page"], "");
        assert_eq!(read_ask(&setup).unwrap().page, None);
        // once the first ends, the next is the window
        drop(held);
        assert!(matches!(claim(&setup, &second).unwrap(), Claim::Window(_)));
    }

    #[test]
    fn the_two_locks_are_two_files_of_the_setup_folder() {
        let setup = Path::new(r"C:\Mk5\data\setup");
        assert_eq!(lock_path(setup), setup.join("window.lock"));
        assert_eq!(up_path(setup), setup.join("window.up"));
        assert_ne!(lock_path(setup), up_path(setup));
    }

    #[test]
    fn the_window_sees_each_new_ask_once_and_not_the_one_it_found() {
        let setup = scratch("window", "polls").join("setup");
        let ask = |at: &str, page| Ask {
            page: Some(page),
            source: None,
            at: at.into(),
        };
        // an ask from before the window opened is not news
        write_ask(&setup, &ask("2026-12-12T09:00:00.000Z", PageId::Import)).unwrap();
        let mut asks = Asks::new(&setup);
        assert_eq!(asks.poll(), None);
        // a new `at` is; the same one again is not
        write_ask(&setup, &ask("2026-12-12T09:00:01.250Z", PageId::Export)).unwrap();
        let got = asks.poll().expect("a new ask");
        assert_eq!(
            (got.page, got.at.as_str()),
            (Some(PageId::Export), "2026-12-12T09:00:01.250Z")
        );
        assert_eq!(asks.poll(), None);
        // a torn or foreign file is nothing
        std::fs::write(ask_path(&setup), "{\"page\":").unwrap();
        assert_eq!(asks.poll(), None);
        std::fs::write(ask_path(&setup), r#"{"page":"nowhere","at":"x"}"#).unwrap();
        assert_eq!(asks.poll(), None);
    }

    #[test]
    fn an_old_windows_ask_is_read_and_an_unknown_word_is_ignored() {
        let setup = scratch("window", "old-ask").join("setup");
        std::fs::create_dir_all(&setup).unwrap();
        // an exported zip's Import.cmd, run with the zip's own older exe
        std::fs::write(
            ask_path(&setup),
            r#"{"page":"import","source":"C:\\x\\Setup\\.","at":"2026-12-12T09:00:00.000Z"}"#,
        )
        .unwrap();
        let ask = read_ask(&setup).expect("the old ask");
        assert_eq!(ask.page, Some(PageId::Import));
        assert_eq!(ask.source, Some(PathBuf::from(r"C:\x\Setup")));
        // an empty page: come forward and keep the page
        std::fs::write(
            ask_path(&setup),
            r#"{"page":"","source":"","at":"2026-12-12T09:00:01.000Z"}"#,
        )
        .unwrap();
        let ask = read_ask(&setup).expect("an empty page is an ask");
        assert_eq!((ask.page, ask.source), (None, None));
        // the phone's pages are this window's now
        std::fs::write(
            ask_path(&setup),
            r#"{"page":"phone:alerts","source":"","at":"2026-12-12T09:00:02.000Z"}"#,
        )
        .unwrap();
        assert_eq!(read_ask(&setup).unwrap().page, Some(PageId::PhoneAlerts));
        // a word that is no page of this window's
        std::fs::write(
            ask_path(&setup),
            r#"{"page":"nowhere","source":"","at":"2026-12-12T09:00:03.000Z"}"#,
        )
        .unwrap();
        assert_eq!(read_ask(&setup), None);
        // no `at`, no ask
        std::fs::write(ask_path(&setup), r#"{"page":"export"}"#).unwrap();
        assert_eq!(read_ask(&setup), None);
    }

    #[test]
    fn a_running_write_or_pack_refuses_the_close_and_a_started_phone_is_asked() {
        let dir = scratch("window", "close");
        let mut st = State::new(
            &Args::default(),
            &dir.join("setup"),
            "x",
            None,
            "2026-12-12",
        );
        assert_eq!(close(&st, false, false), Close::Go);
        assert_eq!(close(&st, false, true), Close::Phone);
        // a pack child and a write refuse whether the phone has been opened or
        // not
        for phone in [false, true] {
            assert_eq!(close(&st, true, phone), Close::Refused);
        }
        st.writing = true;
        assert_eq!(close(&st, false, false), Close::Refused);
        assert_eq!(close(&st, false, true), Close::Refused);
        st.writing = false;
        assert_eq!(close(&st, false, true), Close::Phone);
    }

    #[test]
    fn the_title_is_the_editions_and_fixed() {
        assert_eq!(
            title(),
            if crate::app::PANEL_ONLY {
                "Chat Manager - Settings"
            } else {
                "Cyberdeck Mk.5 - Settings"
            }
        );
        assert_ne!(title(), old_title());
        assert!(old_title().ends_with(" - Maintenance"));
    }
}
