// What happened to a chat, for the device's banners (docs/desk-device-spec.md
// 6.4, `ev`): one new to the list by the panel's own rule (card::arrived), one
// that finished by the lines' (Look::finished), and one deleted or archived,
// from the device or on the PC, whichever view is open there, once it has left
// the list. A session's own: what it does not see, it does not tell later. The
// overlay is another process, so its own come in a file, data/device-gone.json
// (`tell`, written as it sends the row away).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use super::snap;
use crate::events::Look;
use crate::{card, model};

/// A tap whose chat is still listed after this long did nothing.
const GONE_WITHIN_MS: i64 = 30_000;
/// The overlay's deletes and archives, for the link.
pub const FILE: &str = "device-gone.json";

/// The overlay's side: a chat deleted (else archived) there. Nothing with no
/// device: device.json is the link's.
pub fn tell(data: &Path, delete: bool, key: &str, title: &str, now: i64) {
    if !data.join("device.json").exists() {
        return;
    }
    let path = data.join(FILE);
    let mut all = told(&path);
    all.retain(|v| now - model::n(v, "at") < GONE_WITHIN_MS);
    all.push(json!({ "at": now, "delete": delete, "key": key, "title": title }));
    if let Err(e) = chatq_core::fsx::save_text(&path, &Value::Array(all).to_string()) {
        crate::selflog::line(&format!("device: {FILE} not written: {e}"));
    }
}

fn told(path: &Path) -> Vec<Value> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// A banner's title: the chat's, its project's for none, as the overlay's
/// (App::gone_start).
pub fn title_of(row: &Value) -> String {
    named(model::s(row, "title"), model::s(row, "project"))
}

fn named(title: String, project: String) -> String {
    [title, project]
        .into_iter()
        .find(|t| !t.trim().is_empty())
        .unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ev {
    kind: &'static str,
    key: String,
    title: String,
}

impl Ev {
    pub fn body(&self, id: i64) -> String {
        let title = snap::cut(&self.title, snap::ROW_TITLE);
        json!({ "t": "ev", "id": id, "kind": self.kind, "k": self.key, "title": title }).to_string()
    }
}

#[derive(Default)]
pub struct Events {
    /// every key the list has shown; None before the session's first file,
    /// whose rows are the list's start
    known: Option<BTreeSet<String>>,
    /// a new chat waiting for its title, and since when
    wait: Option<(String, i64)>,
    /// chats deleted or archived, each since its tap
    taps: Vec<(Ev, i64)>,
    /// the last look's chats, each with its status
    was: BTreeMap<String, String>,
    /// the overlay's last one taken; None before the first look
    heard: Option<i64>,
}

impl Events {
    /// A delete (else an archive) of a chat was tapped, and its line written.
    pub fn tapped(&mut self, delete: bool, key: &str, title: &str, now: i64) {
        self.taps.retain(|(e, _)| e.key != key);
        let ev = Ev {
            kind: if delete { "done" } else { "failed" },
            key: key.to_string(),
            title: title.to_string(),
        };
        self.taps.push((ev, now));
    }

    /// The overlay's own deletes and archives since the last look.
    pub fn hear(&mut self, data: &Path, now: i64) {
        let from = *self.heard.get_or_insert(now);
        for v in told(&data.join(FILE)) {
            let at = model::n(&v, "at");
            if at > from {
                self.tapped(
                    v["delete"] == true,
                    &model::s(&v, "key"),
                    &model::s(&v, "title"),
                    at,
                );
                self.heard = self.heard.max(Some(at));
            }
        }
    }

    /// What a good, fresh file brings.
    pub fn step(&mut self, file: &Value, now: i64) -> Vec<Ev> {
        let keys = card::quest_keys(file);
        let mut out = Vec::new();
        // the age first: files that were stale meanwhile made no step
        self.taps.retain(|(_, at)| now - at < GONE_WITHIN_MS);
        for (ev, at) in std::mem::take(&mut self.taps) {
            if keys.contains(&ev.key) {
                self.taps.push((ev, at));
            } else if self.was.contains_key(&ev.key) {
                out.push(ev);
            } // else a chat of the Recent or the console's list, never a row here
        }
        let look = Look::of(file);
        for r in &look.rows {
            if look.finished(self.was.get(&r.key).map(String::as_str), r) {
                out.push(Ev {
                    kind: "finished",
                    key: r.key.clone(),
                    title: named(r.title.clone(), r.project.clone()),
                });
            }
        }
        self.was = look.rows.into_iter().map(|r| (r.key, r.status)).collect();
        if let Some(known) = &self.known
            && let Some(key) = card::arrived(known, file)
        {
            self.wait = Some((key, now));
        }
        self.known.get_or_insert_default().extend(keys);
        if let Some((key, at)) = self.wait.take() {
            let rows = model::list(file, "rows");
            let row = rows.into_iter().find(|r| model::s(r, "key") == key);
            if let Some(row) = row {
                if card::titled(file, &key) || now - at >= card::TITLE_WAIT {
                    out.push(Ev {
                        kind: "new",
                        title: title_of(row),
                        key,
                    });
                } else {
                    self.wait = Some((key, at));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    fn file(rows: &[(&str, bool)]) -> Value {
        let row = |(k, titled): &(&str, bool)| json!({"key": k, "kind": "session", "title": format!("T {k}"), "titled": titled});
        testkit::overlay(1, rows.iter().map(row).collect())
    }

    fn said(got: Vec<Ev>) -> Vec<(&'static str, String)> {
        got.into_iter().map(|e| (e.kind, e.key)).collect()
    }

    #[test]
    fn a_new_chat_is_told_once_it_has_its_title() {
        let mut e = Events::default();
        assert!(e.step(&file(&[("s:1", true)]), 0).is_empty(), "the start");
        let two = file(&[("s:1", true), ("s:2", true)]);
        assert_eq!(said(e.step(&two, 1000)), [("new", "s:2".to_string())]);
        assert!(e.step(&two, 2000).is_empty(), "once");
        // one with no title yet waits, at most 10 s
        let three = file(&[("s:1", true), ("s:2", true), ("s:3", false)]);
        assert!(e.step(&three, 3000).is_empty());
        assert!(e.step(&three, 12_999).is_empty());
        assert_eq!(said(e.step(&three, 13_000)), [("new", "s:3".to_string())]);
        // one gone before its title is not told, and one back is known
        let four = file(&[("s:1", true), ("s:4", false)]);
        assert!(e.step(&four, 14_000).is_empty());
        assert!(e.step(&file(&[("s:1", true)]), 15_000).is_empty());
        assert!(e.step(&two, 16_000).is_empty());
    }

    #[test]
    fn a_restored_tab_is_no_new_chat() {
        let mut e = Events::default();
        e.step(&file(&[]), 0);
        let mut f = file(&[("s:1", true)]);
        f["rows"][0]["tab"] = json!(true);
        assert!(e.step(&f, 1000).is_empty());
    }

    #[test]
    fn one_deleted_on_the_pc_is_told_once() {
        let dir = testkit::data_dir("gone");
        tell(&dir, true, "s:1", "One", 500);
        assert!(!dir.join(FILE).exists(), "no device");
        std::fs::write(dir.join("device.json"), "{}").unwrap();
        let mut e = Events::default();
        tell(&dir, true, "s:0", "Before the session", 900);
        e.hear(&dir, 1000);
        e.step(&file(&[("s:1", true), ("s:2", true)]), 1000);
        tell(&dir, true, "s:1", "One", 1100);
        tell(&dir, false, "s:2", "Two", 1200);
        e.hear(&dir, 1300);
        let got = said(e.step(&file(&[]), 1300));
        assert_eq!(
            got,
            [("done", "s:1".to_string()), ("failed", "s:2".to_string())]
        );
        e.hear(&dir, 1400);
        assert!(e.step(&file(&[]), 1400).is_empty());
    }

    #[test]
    fn one_deleted_off_another_list_is_not_told() {
        let mut e = Events::default();
        e.step(&file(&[("s:1", true)]), 0);
        e.tapped(true, "r:2", "A Recent line", 1000);
        assert!(e.step(&file(&[("s:1", true)]), 2000).is_empty());
        assert!(e.step(&file(&[]), 3000).is_empty());
    }

    #[test]
    fn a_chat_that_finishes_is_told_once() {
        let mut e = Events::default();
        let at = |status: &str, by_hand: bool| {
            let mut f = file(&[("s:1", true)]);
            f["rows"][0]["status"] = json!(status);
            f["rows"][0]["stoppedByHand"] = json!(by_hand);
            f
        };
        assert!(e.step(&at("idle", false), 0).is_empty(), "the start");
        assert!(e.step(&at("busy", false), 1000).is_empty());
        let got = e.step(&at("idle", false), 2000);
        assert_eq!(got[0].title, "T s:1");
        assert_eq!(said(got), [("finished", "s:1".to_string())]);
        assert!(e.step(&at("idle", false), 3000).is_empty(), "once");
        // stopped by hand, or not over: no finish
        e.step(&at("busy", false), 4000);
        assert!(e.step(&at("waiting", false), 5000).is_empty());
        e.step(&at("busy", false), 6000);
        assert!(e.step(&at("idle", true), 7000).is_empty());
    }

    #[test]
    fn a_chat_with_no_title_goes_by_its_project() {
        let row = json!({"title": " ", "project": "web-app"});
        assert_eq!(title_of(&row), "web-app");
    }

    #[test]
    fn a_chat_deleted_or_archived_is_told_when_it_leaves() {
        let mut e = Events::default();
        let all = file(&[("s:1", true), ("s:2", true), ("s:3", true)]);
        e.step(&all, 0);
        e.tapped(true, "s:1", "One", 1000);
        e.tapped(false, "s:2", "Two", 1000);
        assert!(e.step(&all, 2000).is_empty(), "still there");
        let got = e.step(&file(&[("s:3", true)]), 3000);
        assert_eq!(
            serde_json::from_str::<Value>(&got[0].body(7)).unwrap(),
            json!({"t": "ev", "id": 7, "kind": "done", "k": "s:1", "title": "One"})
        );
        assert_eq!(said(got)[1], ("failed", "s:2".to_string()));
        // refused by the host, and gone much later for its own reasons
        e.tapped(true, "s:3", "Three", 4000);
        assert!(e.step(&file(&[("s:3", true)]), 34_000).is_empty());
        assert!(e.step(&file(&[]), 35_000).is_empty());
        // gone at the first step after a long gap: too late to say why
        e.step(&file(&[("s:3", true)]), 36_000);
        e.tapped(true, "s:3", "Three", 40_000);
        assert!(e.step(&file(&[]), 70_000).is_empty());
    }
}
