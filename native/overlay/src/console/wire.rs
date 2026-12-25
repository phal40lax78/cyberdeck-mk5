// The console's wire to its host (docs/console-slint-spec.md 2 D2, 3.1, 4.5),
// unchanged from the WPF console's: the lines it reads on stdin, console.lock,
// and its word back in console-ui.json with the `console-ui` wake. Written as
// `Save-ChatConsoleUi` of the WPF overlay wrote it and read as
// [Console::update](native/overlay/collect/src/host/console.rs) reads it. The
// state is one static behind a mutex because a panic's last word is written
// from whichever thread panicked.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use chatq_core::fsx;
use serde_json::{Value, json};

use crate::{selflog, ui};

/// A line on the console's stdin (`Invoke-ChatConsoleLine`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// brought forward, with the keyboard
    Show,
    /// up without being activated or taking the foreground
    Quiet,
    /// the column is closed: the console ends
    Back,
    /// the config read again: the next read of overlay.json
    Reload,
    /// the reset ask answered from the panel or the tray; `stale` when the
    /// ask had changed under the console
    Answer { stale: bool },
    /// what an action of the host's did, for the status line (K15): its tone
    /// (`dim`, `warn` or `error`, the palette's) and its words. The WPF
    /// console's own actions say it in-process (Set-ChatConsoleStatus); a
    /// verb the host carries out says it with this.
    Say { tone: &'static str, text: String },
    /// the first message waiting for this session's chat picked, its box open
    Chat(String),
    /// this very job picked (the panel's See it on a permission asked for)
    Job(String),
}

/// One stdin line, or None for a line it does not know: the words are cased
/// as the host sends them (`switch -CaseSensitive`), `stale` is found
/// whatever its case (`-contains`).
pub fn parse_line(text: &str) -> Option<Line> {
    let mut words = text.split_whitespace();
    match words.next()? {
        "show" => Some(Line::Show),
        "quiet" => Some(Line::Quiet),
        "chat" => words.next().map(|id| Line::Chat(id.to_string())),
        "job" => words.next().map(|id| Line::Job(id.to_string())),
        "back" => Some(Line::Back),
        "reload" => Some(Line::Reload),
        "answer" => Some(Line::Answer {
            stale: words.any(|w| w.eq_ignore_ascii_case("stale")),
        }),
        "say" => {
            let rest = text.trim_start().strip_prefix("say")?.trim_start();
            let (tone, said) = rest.split_once(char::is_whitespace)?;
            let tone = ["dim", "warn", "error"]
                .into_iter()
                .find(|t| t.eq_ignore_ascii_case(tone))?;
            let said = said.trim();
            (!said.is_empty()).then(|| Line::Say {
                tone,
                text: said.to_string(),
            })
        }
        _ => None,
    }
}

/// console-ui.json's body: {pid, at, shown, underWay, events, request, hwnd}.
/// `request` is null: the console follows no watcher request (D15). `hwnd` is
/// the window's number, 0 before there is one: the panel moves it by it.
pub fn word(
    pid: u32,
    at: i64,
    shown: bool,
    under_way: bool,
    events: &[Value],
    hwnd: isize,
) -> Value {
    json!({ "pid": pid, "at": at, "shown": shown, "underWay": under_way,
        "events": events, "request": null, "hwnd": hwnd })
}

/// What a word says that the host acts on: whether the console shows, and the
/// news it carries by id. A change sends the wake.
fn signature(shown: bool, events: &[Value]) -> String {
    let ids: Vec<&str> = events
        .iter()
        .map(|e| e.get("id").and_then(Value::as_str).unwrap_or(""))
        .collect();
    format!("{shown}|{}", ids.join(","))
}

struct Wire {
    data: PathBuf,
    pid: u32,
    /// console.lock, held until the last word is written
    lock: Option<File>,
    hwnd: isize,
    shown: bool,
    under_way: bool,
    events: Vec<Value>,
    sig: Option<String>,
    stopped: bool,
}

static WIRE: Mutex<Option<Wire>> = Mutex::new(None);

fn with_wire<R>(f: impl FnOnce(&mut Wire) -> R) -> Option<R> {
    let mut g = WIRE.lock().unwrap_or_else(PoisonError::into_inner);
    g.as_mut().map(f)
}

/// console.lock, as `Start-ChatConsoleHost` opens it
/// (FileShare None): Err when another console holds it.
pub fn lock(data: &Path) -> std::io::Result<File> {
    fsx::try_lock(&data.join("console.lock"))
}

/// The wire starts: its lock is kept, its first word not yet written (the host
/// holds the panel back until the console says how it is, so that word waits
/// for a window to show, [set_shown]).
pub fn begin(data: &Path, pid: u32, lock: File) {
    let mut g = WIRE.lock().unwrap_or_else(PoisonError::into_inner);
    *g = Some(Wire {
        data: data.to_path_buf(),
        pid,
        lock: Some(lock),
        hwnd: 0,
        shown: false,
        under_way: false,
        events: Vec::new(),
        sig: None,
        stopped: false,
    });
}

/// The window's number, for the words written from now on.
pub fn set_window(hwnd: isize) {
    with_wire(|w| w.hwnd = hwnd);
}

/// Whether the console shows as the console, and the word written for it.
pub fn set_shown(shown: bool) {
    with_wire(|w| {
        w.shown = shown;
        w.save();
    });
}

/// Whether something is under way that the host must not restart over: a
/// step, the folder dialog. The word is written on a change, and not before
/// the first show (as [save]).
pub fn set_under_way(on: bool) {
    with_wire(|w| {
        if w.under_way != on {
            w.under_way = on;
            if w.sig.is_some() || w.shown {
                w.save();
            }
        }
    });
}

/// The word again, as new as the clock: the 3 s timer keeps it under the 30 s
/// the host reads `shown` from. Nothing is written before the first show.
pub fn save() {
    with_wire(|w| {
        if w.sig.is_some() || w.shown {
            w.save();
        }
    });
}

impl Wire {
    fn save(&mut self) {
        let body = word(
            self.pid,
            ui::epoch_ms(),
            self.shown,
            self.under_way,
            &self.events,
            self.hwnd,
        );
        let path = self.data.join("console-ui.json");
        if let Err(e) = fsx::save_text(&path, &body.to_string()) {
            selflog::line(&format!("console-ui.json not written: {e}"));
            return;
        }
        let sig = signature(self.shown, &self.events);
        if self.sig.as_deref() != Some(&sig) {
            self.sig = Some(sig);
            wake(&self.data);
        }
    }

    /// The last word, `shown: false`, the lock let go, and the log's last line.
    /// Only the first call does it: an end and a panic may both come.
    fn stop(&mut self, why: &str) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        self.shown = false;
        self.under_way = false;
        self.hwnd = 0;
        // a console that fails before its first word says nothing: a last
        // word would be its first, and the host reads "ended before its first
        // word" (Console::update) from there being none, to start the WPF
        // console instead (spec 3.3)
        if self.sig.is_some() {
            self.save();
        }
        self.lock = None;
        selflog::line(&format!("console {} stopped ({why})", self.pid));
    }
}

/// `console-ui` in overlay-cmd, for the host's next pass to come at once
/// (Send-ChatOverlayCommand): "<utc time> <verb>", as the panel writes its own.
fn wake(data: &Path) {
    let line = format!(
        "{} console-ui\n",
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ")
    );
    if let Err(e) = fsx::append(&data.join("overlay-cmd"), &line) {
        selflog::line(&format!("overlay-cmd not written: {e}"));
    }
}

/// A verb to the host (4.4), as [App::cmd](native/overlay/src/app.rs) appends
/// its own - "<utc time> <verb>" in overlay-cmd - and the `console-ui` wake
/// behind it, so the host's next pass comes at once and takes it. False when
/// the wire has not begun or the file cannot be written (said in the log).
pub fn send_verb(verb: &str) -> bool {
    with_wire(|w| {
        let line = format!(
            "{} {verb}\n",
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ")
        );
        if let Err(e) = fsx::append(&w.data.join("overlay-cmd"), &line) {
            selflog::line(&format!("overlay-cmd not written: {e}"));
            return false;
        }
        wake(&w.data);
        true
    })
    .unwrap_or(false)
}

/// The console is over: `why` is eof, host, back or failed (or a test's).
/// After a panic the lock on the state may be held by the thread that
/// panicked, so a `failed` stop only tries it.
pub fn stop(why: &str) {
    if why == "failed" {
        match WIRE.try_lock() {
            Ok(mut g) => {
                if let Some(w) = g.as_mut() {
                    w.stop(why);
                }
            }
            Err(std::sync::TryLockError::Poisoned(p)) => {
                if let Some(w) = p.into_inner().as_mut() {
                    w.stop(why);
                }
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                selflog::line("console stopped (failed), its last word not written");
            }
        }
    } else {
        with_wire(|w| w.stop(why));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_one_of_eight_words_cased_as_the_host_sends_them() {
        assert_eq!(parse_line("show"), Some(Line::Show));
        assert_eq!(parse_line("quiet\r"), Some(Line::Quiet));
        assert_eq!(
            parse_line("chat  abc-1\r"),
            Some(Line::Chat("abc-1".into()))
        );
        assert_eq!(parse_line("chat"), None, "no chat");
        assert_eq!(parse_line("job 0a-1\r"), Some(Line::Job("0a-1".into())));
        assert_eq!(parse_line("job"), None, "no job");
        assert_eq!(parse_line("key"), None, "the hotkey is the panel's");
        assert_eq!(parse_line("  back  "), Some(Line::Back));
        assert_eq!(parse_line("reload"), Some(Line::Reload));
        assert_eq!(parse_line("answer"), Some(Line::Answer { stale: false }));
        assert_eq!(
            parse_line("answer stale"),
            Some(Line::Answer { stale: true })
        );
        assert_eq!(
            parse_line("answer x STALE"),
            Some(Line::Answer { stale: true })
        );
        // `say`: a tone of the palette, then the words as they are
        assert_eq!(
            parse_line("say warn the  chats changed\r"),
            Some(Line::Say {
                tone: "warn",
                text: "the  chats changed".into()
            })
        );
        assert_eq!(
            parse_line("say DIM done"),
            Some(Line::Say {
                tone: "dim",
                text: "done".into()
            })
        );
        assert_eq!(parse_line("say loud hi"), None, "no such tone");
        assert_eq!(parse_line("say warn"), None, "no words");
        assert_eq!(parse_line("say"), None);
        // the verb is cased, as `switch -CaseSensitive` has it
        assert_eq!(parse_line("Show"), None);
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("quit"), None);
    }

    /// The word is what Console::update reads: pid, at, shown, underWay,
    /// events, a null request and the window.
    #[test]
    fn its_word_has_the_seven_keys_the_host_reads() {
        let events = [json!({"id": "c-1"})];
        let w = word(42, 1_800_000_000_000, true, false, &events, 3_214_567);
        assert_eq!(w["pid"], 42);
        assert_eq!(w["at"], 1_800_000_000_000_i64);
        assert_eq!(w["shown"], true);
        assert_eq!(w["underWay"], false);
        assert_eq!(w["events"][0]["id"], "c-1");
        assert!(w["request"].is_null());
        assert_eq!(w["hwnd"], 3_214_567);
        assert_eq!(w.as_object().unwrap().len(), 7);
    }

    #[test]
    fn the_wake_goes_when_shown_or_the_news_change_not_for_the_clock() {
        let a = signature(true, &[]);
        assert_eq!(a, signature(true, &[]));
        assert_ne!(a, signature(false, &[]));
        assert_ne!(a, signature(true, &[json!({"id": "e-1"})]));
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("console-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// One thread of the test run at a time owns the static: the whole life of
    /// a console's wire in one test.
    #[test]
    fn the_word_is_written_then_the_last_one_says_shown_false_and_frees_the_lock() {
        let d = dir("wire");
        let lock1 = lock(&d).unwrap();
        assert!(lock(&d).is_err(), "a second console finds the lock");
        begin(&d, 4242, lock1);
        let read = || -> Value {
            serde_json::from_slice(&std::fs::read(d.join("console-ui.json")).unwrap()).unwrap()
        };
        let cmds = || std::fs::read_to_string(d.join("overlay-cmd")).unwrap_or_default();
        save();
        assert!(!d.join("console-ui.json").exists(), "nothing before a show");
        set_window(77);
        set_shown(true);
        let w = read();
        assert_eq!(
            (w["pid"].clone(), w["shown"].clone()),
            (json!(4242), json!(true))
        );
        assert_eq!(w["hwnd"], 77);
        assert_eq!(cmds().matches(" console-ui\n").count(), 1);
        save();
        assert_eq!(cmds().matches(" console-ui\n").count(), 1, "the clock only");
        set_under_way(true);
        assert_eq!(read()["underWay"], true);
        stop("back");
        let w = read();
        assert_eq!(
            (w["shown"].clone(), w["underWay"].clone()),
            (json!(false), json!(false))
        );
        assert_eq!(w["hwnd"], 0, "no window once it is gone");
        assert_eq!(cmds().matches(" console-ui\n").count(), 2, "shown changed");
        assert!(lock(&d).is_ok(), "the lock is let go");
        let at = read()["at"].clone();
        stop("failed");
        assert_eq!(read()["at"], at, "only the first stop writes");
        // a verb to the host: its own line, the wake behind it
        let before = cmds();
        assert!(send_verb("config theme light"));
        let lines: Vec<String> = cmds()[before.len()..].lines().map(String::from).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].ends_with("Z config theme light"), "{}", lines[0]);
        assert!(lines[1].ends_with("Z console-ui"), "{}", lines[1]);
        // one that fails before its first show leaves no word, so the host
        // sees an early end (Console::update), and still lets go of the lock
        let d2 = dir("wire-early");
        begin(&d2, 4243, lock(&d2).unwrap());
        stop("failed");
        assert!(!d2.join("console-ui.json").exists(), "no first word");
        assert!(lock(&d2).is_ok(), "the lock is let go");
        *WIRE.lock().unwrap() = None;
        assert!(!send_verb("config theme dark"), "no wire, no line");
    }
}
