// A queued run that meets a permission prompt asks the phone, and this PC can
// answer it too, in the Queue window and nowhere else (permit.rs); so can a
// chat the user runs (native/SPEC.md 5.5.9). The panel and the character only
// say that one asks, and open that window at it: their clicks and verbs can come from a file in data/, and nothing that
// can only write a file there may allow a call.

use std::rc::Rc;

use chatq_core::time::Flavour;
use serde_json::{Value, json};

use super::App;
use crate::device::cards::LIVE_DIR;

impl App {
    /// Once a second: the requests still open and unanswered. Looked for only
    /// where there is a data/permit or a data/permit-live folder; a changed list is put in the
    /// snapshot's header, and the tick's redraw draws it.
    pub(super) fn permits_tick(&mut self) {
        let there = ["permit", LIVE_DIR]
            .iter()
            .any(|d| self.data.join(d).is_dir());
        let list: Vec<Value> = if there {
            let now = chrono::Utc::now();
            crate::permit::open(&mut self.permits_seen, &self.data, Flavour::Desktop, now)
                .into_iter()
                .filter(|a| !a.answered)
                .map(|a| {
                    json!({"job": a.job, "rid": a.rid, "seq": a.seq, "title": a.title,
                        "tool": a.tool, "risk": a.risk, "until": a.until})
                })
                .collect()
        } else {
            Vec::new()
        };
        if list != self.permits {
            self.permits = list;
            self.put_permits();
        }
    }

    /// `header.permit` of the snapshot in hand made the list of the last
    /// tick, over whatever it says: a snapshot the host wrote has none.
    pub(super) fn put_permits(&mut self) {
        let had = self.snap.get("header").and_then(|h| h.get("permit"));
        if self.permits.is_empty() && had.is_none() {
            return;
        }
        let mut v = (*self.snap).clone();
        v["header"]["permit"] = self.permits.clone().into();
        self.snap = Rc::new(v);
    }
}

#[cfg(test)]
mod tests {
    use chatq_core::fsx;
    use chatq_core::wire::b64url_encode;
    use serde_json::{Value, json};
    use std::time::Instant;

    use crate::app::test_app;
    use crate::device::testkit::{self, JOB, PERMIT_RID};
    use crate::model;

    fn asked(a: &super::App) -> Vec<Value> {
        model::permits(&a.snap).into_iter().cloned().collect()
    }

    /// A snapshot of the host's, with `commands`, taken as a tick takes one.
    fn take(a: &mut super::App, commands: Value) {
        let now = chrono::Utc::now().timestamp_millis();
        let mut v = testkit::overlay(now, Vec::new());
        v["commands"] = commands;
        let t = Instant::now();
        assert!(a.hold.take(Some(v.to_string().as_bytes()), t));
        a.taken(t);
    }

    #[test]
    fn an_open_request_is_put_in_the_header_until_it_is_answered() {
        let mut a = test_app("permits-header");
        take(&mut a, json!([]));
        a.permits_tick();
        assert!(asked(&a).is_empty());
        assert!(a.snap["header"].get("permit").is_none());
        testkit::permit(&a.data);
        a.permits_tick();
        let p = asked(&a).remove(0);
        assert_eq!(
            (p["job"].as_str(), p["seq"].as_i64()),
            (Some(JOB), Some(12))
        );
        assert_eq!(p["tool"], "Bash");
        assert_eq!(p["risk"], "", "npm test is none of them");
        assert_eq!(p["title"], "Fix the login");
        // a new snapshot comes without them, and has them at once
        take(&mut a, json!([]));
        assert_eq!(asked(&a).len(), 1);
        let answer = a
            .data
            .join("permit")
            .join(JOB)
            .join(format!("{PERMIT_RID}.ans.json"));
        fsx::save_text(&answer, "{}").unwrap();
        a.permits_tick();
        assert!(asked(&a).is_empty());
    }

    /// A chat of the user's own is announced by its title, with no data/permit
    /// folder at all.
    #[test]
    #[cfg(windows)]
    fn a_chats_own_request_is_put_in_the_header_by_its_title() {
        let mut a = test_app("permits-live");
        take(&mut a, json!([]));
        let held = testkit::live(&a.data);
        a.permits_tick();
        let p = asked(&a).remove(0);
        assert_eq!(
            (p["job"].as_str(), p["title"].as_str(), p["tool"].as_str()),
            (Some("live"), Some("Tidy the notes"), Some("Bash"))
        );
        drop(held);
        a.permits_tick();
        assert!(asked(&a).is_empty());
    }

    /// The scene's file, the panel's verbs and the snapshot's commands are all
    /// a hostile write in data/ reaches: none of them answers, a phone paired.
    #[test]
    fn no_file_in_data_answers_a_request() {
        let mut a = test_app("permits-files");
        testkit::permit(&a.data);
        #[cfg(windows)]
        let _held = testkit::live(&a.data);
        let key = json!({"value": testkit::protect(&b64url_encode(&[5; 32])), "protected": true});
        let cfg = json!({"reply": {"on": true, "key": key}});
        fsx::save_text(&a.data.join("config.json"), &cfg.to_string()).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let commands: Vec<Value> = [
            "permit-see".to_string(),
            "permit".to_string(),
            format!("permit allow {JOB}"),
            format!("permit-allow {JOB} {PERMIT_RID}"),
            format!("permit allow live:{}", testkit::LIVE_RID),
        ]
        .iter()
        .enumerate()
        .map(|(i, verb)| json!({"id": i + 1, "at": now + 60_000, "verb": verb}))
        .collect();
        take(&mut a, commands.into());
        a.permits_tick();
        let all = if cfg!(windows) { 2 } else { 1 };
        assert_eq!(asked(&a).len(), all);
        let lines = [
            "drive click permit-see",
            "drive click reply:permit-see",
            "drive click permit-allow",
            "drive key permit-see",
            "drive menu permit-see",
            r#"say {"name":"x","text":"y","replies":[{"id":"permit-see","label":"Allow"}]}"#,
            "drive say-pick 0",
        ];
        fsx::save_text(&a.data.join("scene-in"), &lines.join("\n")).unwrap();
        a.cue_poll();
        // the box up now picked too, whichever it is
        a.redraw();
        fsx::save_text(&a.data.join("scene-in"), "drive say-pick 0").unwrap();
        a.cue_poll();
        fsx::save_text(&a.data.join("overlay-cmd"), "permit-see\npermit allow\n").unwrap();
        a.permits_tick();
        let dirs = [a.data.join("permit").join(JOB), a.data.join("permit-live")];
        let written: Vec<String> = (dirs.iter())
            .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".ans.json"))
            .collect();
        assert!(written.is_empty(), "{written:?}");
        assert_eq!(asked(&a).len(), all);
    }
}
