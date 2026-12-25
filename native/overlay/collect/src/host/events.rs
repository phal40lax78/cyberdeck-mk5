//! The host's news for its panel, as the PowerShell headless host keeps it
//! ([Add-ChatOverlayEvent](src/overlay-host.ps1)): each piece an event in
//! the snapshot's `events`, id `<host start ms>-<n>`, until the panel says
//! it has seen it (overlay-ui.json's `seen`) or 10 minutes pass
//! ([Update-ChatOverlayEvents](src/overlay-host.ps1)); in
//! overlay-events.json meanwhile, which the next host reads back
//! (Read-ChatOverlayEvents (removed in 0.12.0)). Two kinds: `balloon`,
//! what the tray would show ([Show-ChatOverlayBalloon](src/overlay-host.ps1),
//! the memory and leak news among them, [show_memory]), and `said`, the
//! panel's said marker ([Add-ChatOverlaySaid](src/overlay-host.ps1)).
//! Pinned by native/vectors/overlay-hostevents.json.
//!
//! The file is written as UTF-8 by serde, where 5.1's ConvertTo-Json
//! escapes `<`, `>`, `&` and `'`: the same text to every reader. An event
//! read back whose `at` the `[int64]` cast throws on, which ends the
//! PowerShell host, is passed over, as [super::verbs]'s `done` is.

use crate::leaks::Leak;
use crate::memory::MemLow;
use crate::notes::{leak_text, memory_text};
use crate::types::{CiSet, ELLIPSIS};
use crate::words::{ps_int64, text};
use chatq_core::fsx;
use chatq_core::json::{get, truthy};
use chatq_core::time::Flavour;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// An event is dropped this long after its `at`.
pub const KEEP_MS: i64 = 10 * 60 * 1000;
/// Windows cuts a balloon's text past 255; PowerShell first, past this.
const TEXT_MOST: usize = 250;

/// One balloon, as [Show-ChatOverlayBalloon](src/overlay-host.ps1) takes
/// it: its defaults `Mk.5`, 6000 ms, no icon, no kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Balloon {
    pub text: String,
    pub title: String,
    pub ms: i32,
    /// `None`, `Info`, `Warning`, `Error`
    pub icon: String,
    /// what a click on it means (`click`): `ask`, `memory`, `leak`, ...
    pub kind: String,
    pub keys: Vec<String>,
}

impl Balloon {
    pub fn new(text: impl Into<String>) -> Balloon {
        Balloon {
            text: text.into(),
            title: "Mk.5".into(),
            ms: 6000,
            icon: "None".into(),
            kind: String::new(),
            keys: Vec::new(),
        }
    }
}

/// A said marker: [Get-ChatOverlayOpenSay](src/overlay-host.ps1)'s Kind,
/// Text, Tone, and Keep, the seconds it stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Say {
    pub kind: &'static str,
    pub text: String,
    pub tone: &'static str,
    pub keep: i32,
}

/// The host's events, and where they are kept.
#[derive(Clone, Debug)]
pub struct Events {
    /// `$H.EventBase`: the host's start, epoch ms
    base: i64,
    /// `$H.EventN`: the last event's number
    n: u64,
    list: Vec<Value>,
    path: PathBuf,
    /// `$H.Closing`: a close by hand on its way ([super::close]), whose
    /// balloon alone is let through - another would cover it before it is
    /// read
    pub closing: bool,
}

/// `[int64]` of an event's field, a missing one `$null`'s 0.
fn int64_of(e: &Value, name: &str) -> Option<i64> {
    ps_int64(Some(get(Some(e), name).unwrap_or(&Value::Null)))
}

/// `$Text.Substring(0, 249) + '…'` past 250 UTF-16 units; a surrogate cut
/// in half becomes U+FFFD, as it does on its way to disk.
pub(crate) fn cut(t: &str) -> String {
    if t.encode_utf16().count() <= TEXT_MOST {
        return t.to_string();
    }
    let u: Vec<u16> = t.encode_utf16().take(TEXT_MOST - 1).collect();
    format!("{}{ELLIPSIS}", String::from_utf16_lossy(&u))
}

impl Events {
    /// None yet, for a host started at `base` (epoch ms), kept at `path`.
    pub fn new(path: PathBuf, base: i64) -> Events {
        Events {
            base,
            n: 0,
            list: Vec::new(),
            path,
            closing: false,
        }
    }

    /// The host's start: what the last host left in the file, each an
    /// object with an `id` and an `at` 10 minutes old at most at `now_ms`.
    /// Not written again until something changes.
    pub fn read_back(&mut self, now_ms: i64, fl: Flavour) {
        let cut = now_ms - KEEP_MS;
        let read = fsx::read_json(&self.path, fl);
        let items: Vec<Value> = match read {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a,
            Some(v) => vec![v],
        };
        self.list.extend(items.into_iter().filter(|e| {
            e.is_object()
                && truthy(get(Some(e), "id"))
                && int64_of(e, "at").is_some_and(|a| a >= cut)
        }));
    }

    /// [Add-ChatOverlayEvent](src/overlay-host.ps1): the next id, `at`
    /// `now_ms`, `kind`, then `data` (given in sorted order); the file
    /// written, an error to `log`.
    fn add(
        &mut self,
        kind: &str,
        data: Vec<(&str, Value)>,
        now_ms: i64,
        log: &mut dyn FnMut(String),
    ) {
        self.n += 1;
        let mut e = Map::new();
        e.insert("id".into(), json!(format!("{}-{}", self.base, self.n)));
        e.insert("at".into(), json!(now_ms));
        e.insert("kind".into(), json!(kind));
        for (k, v) in data {
            e.insert(k.into(), v);
        }
        self.list.push(Value::Object(e));
        self.save(log);
    }

    /// Save-ChatOverlayEvents: an error said
    /// (quietly) as `overlay-events.json: <why>`.
    fn save(&self, log: &mut dyn FnMut(String)) {
        if let Err(e) = fsx::save_text(&self.path, &self.value().to_string()) {
            log(format!("overlay-events.json: {e}"));
        }
    }

    /// The console's news taken as the host's own
    /// (Update-ChatOverlayConsoleChild): any `kind`,
    /// its `data` as given - a name given twice, as the hashtable has it,
    /// the first's place and the last's value - in sorted order, case-blind
    /// as Sort-Object puts it. No [Events::closing] gate:
    /// Add-ChatOverlayEvent has none.
    pub fn news(
        &mut self,
        kind: &str,
        data: Vec<(String, Value)>,
        now_ms: i64,
        log: &mut dyn FnMut(String),
    ) {
        let mut d: Vec<(String, Value)> = Vec::new();
        for (k, v) in data {
            match d.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&k)) {
                Some(e) => e.1 = v,
                None => d.push((k, v)),
            }
        }
        d.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        let data = d.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.add(kind, data, now_ms, log);
    }

    /// [Show-ChatOverlayBalloon](src/overlay-host.ps1) on the headless
    /// host: an event of kind balloon, its text cut past 250 and its empty
    /// keys dropped; nothing for no text, nor for one not the close's while
    /// [Events::closing] - dropped, not held.
    pub fn balloon(&mut self, b: &Balloon, now_ms: i64, log: &mut dyn FnMut(String)) {
        if b.text.is_empty() || (self.closing && b.kind != "close") {
            return;
        }
        let keys: Vec<&String> = b.keys.iter().filter(|k| !k.is_empty()).collect();
        let data = vec![
            ("click", json!(b.kind)),
            ("icon", json!(b.icon)),
            ("keys", json!(keys)),
            ("ms", json!(b.ms)),
            ("text", json!(cut(&b.text))),
            ("title", json!(b.title)),
        ];
        self.add("balloon", data, now_ms, log);
    }

    /// [Add-ChatOverlaySaid](src/overlay-host.ps1): an event of kind said,
    /// `about` the key of the row it is about.
    pub fn said(&mut self, s: &Say, about: &str, now_ms: i64, log: &mut dyn FnMut(String)) {
        let ms = i64::from(s.keep) * 1000;
        self.said_as(s.kind, &s.text, s.tone, ms, about, now_ms, log);
    }

    /// [Events::said] by its fields as the event carries them: `said` the
    /// kind, `ms` how long it stays - a step's said marker made again here
    /// ([super::act]).
    #[allow(clippy::too_many_arguments)]
    pub fn said_as(
        &mut self,
        said: &str,
        text: &str,
        tone: &str,
        ms: i64,
        about: &str,
        now_ms: i64,
        log: &mut dyn FnMut(String),
    ) {
        let data = vec![
            ("about", json!(about)),
            ("ms", json!(ms)),
            ("said", json!(said)),
            ("text", json!(text)),
            ("tone", json!(tone)),
        ];
        self.add("said", data, now_ms, log);
    }

    /// [Update-ChatOverlayEvents](src/overlay-host.ps1), each pass: those
    /// overlay-ui.json's `seen` names (each as `[string]` gives it, case-
    /// blind as a hashtable's keys) or 10 minutes old at `now_ms` dropped,
    /// and the file written again only when that dropped any.
    pub fn prune(&mut self, ui: Option<&Value>, now_ms: i64, log: &mut dyn FnMut(String)) {
        let mut seen = CiSet::new();
        let items: Vec<&Value> = match get(ui, "seen") {
            Some(Value::Array(a)) => a.iter().collect(),
            Some(s) => vec![s],
            None => Vec::new(),
        };
        for s in items.into_iter().filter(|s| truthy(Some(s))) {
            seen.insert(text(Some(s)), ());
        }
        let cut = now_ms - KEEP_MS;
        let n = self.list.len();
        self.list.retain(|e| {
            let id = text(get(Some(e), "id"));
            let old = int64_of(e, "at").is_some_and(|a| a < cut);
            !(old || seen.contains_key(&id))
        });
        if self.list.len() != n {
            self.save(log);
        }
    }

    /// `@($H.Events)`, as the snapshot and the file carry them.
    pub fn value(&self) -> Value {
        Value::Array(self.list.clone())
    }
}

/// [Show-ChatOverlayMemory](src/overlay-host.ps1) after a pass: Windows'
/// memory gone low, or programs growing fast, said in one balloon - a
/// second would cover the first before it is read. The news is the pass's
/// (with its own 15 and 30 minutes between, [crate::memory],
/// [crate::leaks]); None and none says nothing.
pub fn show_memory(
    events: &mut Events,
    mem: Option<MemLow>,
    leaks: Vec<Leak>,
    now_ms: i64,
    log: &mut dyn FnMut(String),
) {
    let grow = leaks
        .iter()
        .map(|l| leak_text(&l.to_json()))
        .collect::<Vec<_>>()
        .join("; ");
    let b = match mem {
        None if grow.is_empty() => return,
        None => Balloon {
            title: "Mk.5 - a program keeps growing".into(),
            icon: "Warning".into(),
            kind: "leak".into(),
            ms: 10000,
            ..Balloon::new(format!(
                "{grow}. Closing it gives the memory back before a VS Code window runs out and takes its chats down with it."
            ))
        },
        Some(m) => {
            let full = memory_text(&m.to_json());
            let mut t = full
                .strip_prefix("memory low: ")
                .unwrap_or(&full)
                .to_string();
            if !grow.is_empty() {
                t += &format!(". {grow}");
            }
            Balloon {
                title: "Mk.5 - memory low".into(),
                icon: "Warning".into(),
                kind: "memory".into(),
                ms: 10000,
                ..Balloon::new(format!(
                    "{t}. A VS Code window that runs out of memory takes its chats down with it - close what you can spare."
                ))
            }
        }
    };
    events.balloon(&b, now_ms, log);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("overlay-events.json")
    }

    fn none(_: String) {}

    #[test]
    fn ids_run_on_from_the_hosts_start_and_the_file_follows() {
        let p = dir("collect-host-events-ids");
        let mut ev = Events::new(p.clone(), 1000);
        ev.balloon(&Balloon::new("one"), 5000, &mut none);
        ev.said(
            &Say {
                kind: "done",
                text: "opened 'x'".into(),
                tone: "dim",
                keep: 5,
            },
            "s:a",
            6000,
            &mut none,
        );
        let v = ev.value();
        assert_eq!(v[0]["id"], "1000-1");
        assert_eq!(v[1]["id"], "1000-2");
        assert_eq!(v[1]["ms"], 5000);
        let keys: Vec<&str> = v[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "id", "at", "kind", "click", "icon", "keys", "ms", "text", "title"
            ]
        );
        let file: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(file, v);
    }

    #[test]
    fn a_text_past_250_is_cut_to_249_and_an_ellipsis_a_split_pair_lost() {
        assert_eq!(cut(&"a".repeat(250)), "a".repeat(250));
        let c = cut(&"a".repeat(251));
        assert_eq!(c.encode_utf16().count(), 250);
        assert!(c.ends_with(ELLIPSIS));
        // the 249th unit the first half of a pair
        let t = format!("{}\u{1F600}b", "a".repeat(248));
        assert_eq!(cut(&t), format!("{}\u{FFFD}{ELLIPSIS}", "a".repeat(248)));
    }

    #[test]
    fn seen_and_old_ones_go_and_only_then_is_the_file_written() {
        let p = dir("collect-host-events-prune");
        let mut ev = Events::new(p.clone(), 7);
        ev.balloon(&Balloon::new("a"), 0, &mut none);
        ev.balloon(&Balloon::new("b"), KEEP_MS, &mut none);
        std::fs::remove_file(&p).unwrap();
        ev.prune(Some(&json!({ "seen": [] })), KEEP_MS, &mut none);
        assert!(!p.exists());
        ev.prune(Some(&json!({ "SEEN": "7-2" })), KEEP_MS + 1, &mut none);
        assert_eq!(ev.value(), json!([]));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "[]");
    }

    #[test]
    fn while_a_close_is_on_its_way_its_balloon_alone_goes_and_saids_still_do() {
        let p = dir("collect-host-events-closing");
        let mut ev = Events::new(p, 1);
        ev.closing = true;
        ev.balloon(&Balloon::new("dropped"), 0, &mut none);
        let close = Balloon {
            kind: "close".into(),
            ..Balloon::new("kept")
        };
        ev.balloon(&close, 0, &mut none);
        let s = Say {
            kind: "done",
            text: "x".into(),
            tone: "dim",
            keep: 5,
        };
        ev.said(&s, "s:a", 0, &mut none);
        let v = ev.value();
        assert_eq!(v.as_array().unwrap().len(), 2, "{v}");
        assert_eq!(v[0]["text"], "kept");
        assert_eq!(v[0]["id"], "1-1");
        ev.closing = false;
        ev.balloon(&Balloon::new("again"), 0, &mut none);
        assert_eq!(ev.value()[2]["text"], "again");
    }

    #[test]
    fn a_file_that_cannot_be_written_is_said() {
        let p = dir("collect-host-events-unwritten");
        std::fs::create_dir_all(&p).unwrap();
        let mut said = Vec::new();
        let mut ev = Events::new(p, 1);
        ev.balloon(&Balloon::new("a"), 0, &mut |l| said.push(l));
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("overlay-events.json: "), "{said:?}");
    }
}
