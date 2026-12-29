//! held.rs's unit tests: the hold's
//! report lines and the summary's text (what a person reads, spec D11), and
//! the claim's branches. The files themselves are the vector's
//! (native/vectors/held-files.json).

use super::*;
use chrono::{DateTime, FixedOffset, Utc};

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn kst() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

/// Eight bytes that name a claim `held-abcdefgh.sending`.
fn random(buf: &mut [u8]) {
    for (n, b) in buf.iter_mut().enumerate() {
        *b = n as u8;
    }
}

/// A data folder, a culture and a clock: 23:00 in Seoul, inside 22:00-07:00.
struct Fix {
    paths: Paths,
    culture: Culture,
    now: Instant,
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.paths.root);
    }
}

impl Fix {
    fn new(name: &str) -> Fix {
        let root =
            std::env::temp_dir().join(format!("chatq-send-held-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        Fix {
            paths: Paths::new(root.to_str().unwrap()),
            culture: Culture::invariant(),
            now: utc("2026-10-15T14:00:00Z"),
        }
    }

    fn cx(&self) -> Ctx<'_> {
        Ctx {
            paths: &self.paths,
            now: self.now,
            quiet_now: self.now,
            fl: Flavour::Core,
            zone: kst(),
            culture: &self.culture,
            random: &random,
        }
    }

    fn held(&self) -> Vec<String> {
        read_lines_or_none(&self.paths.held()).unwrap()
    }

    fn put(&self, name: &str, lines: &[&str]) -> PathBuf {
        let p = Path::new(&self.paths.data).join(name);
        fs::write(&p, lines.join("\n") + "\n").unwrap();
        p
    }
}

fn quiet() -> Value {
    json!({ "quietHours": { "from": "22:00", "to": "07:00" } })
}

fn item(at: &str, event: &str, text: &str) -> Value {
    json!({ "at": at, "event": event, "text": text, "priority": 0, "seq": null })
}

#[test]
fn a_held_alert_is_written_and_reported() {
    let f = Fix::new("hold");
    let job = json!({ "seq": 7, "title": "fix the build" });
    let h = hold_alert(
        &f.cx(),
        &quiet(),
        "done",
        "all  done\n now",
        1,
        Some(&job),
        false,
    );
    // 23:00 in Seoul: the window ends at 07:00 the next morning
    assert_eq!(
        h,
        Hold::Held {
            until: "07:00".into()
        }
    );
    assert_eq!(h.report().unwrap(), "phone: held - quiet hours until 07:00");
    assert_eq!(h.error().unwrap(), "quiet hours - held until 07:00");
    let line: Value = serde_json::from_str(&f.held()[0]).unwrap();
    assert_eq!(
        line,
        json!({
            "at": "2026-10-15T14:00:00.0000000Z", "event": "done", "text": "all done now",
            "priority": 1, "seq": 7, "title": "fix the build",
            "until": "2026-10-15T22:00:00.0000000Z",
        })
    );
    // the keys are in PowerShell's order
    assert!(f.held()[0].starts_with(r#"{"at":"#));
    assert!(f.held()[0].find(r#""seq""#) < f.held()[0].find(r#""title""#));
}

#[test]
fn what_is_never_held() {
    let f = Fix::new("never");
    let h =
        |event: &str, loud: bool, cfg: &Value| hold_alert(&f.cx(), cfg, event, "t", 0, None, loud);
    assert_eq!(h("done", true, &quiet()), Hold::Free, "-Loud");
    for e in ["summary", "TEST", "Reply", "pair"] {
        assert_eq!(h(e, false, &quiet()), Hold::Free, "{e}");
    }
    // failed is urgent unless the list says otherwise; an empty list is none
    assert_eq!(h("FAILED", false, &quiet()), Hold::Free);
    let none = json!({ "quietHours": { "from": "22:00", "to": "07:00", "urgent": [] } });
    assert!(matches!(h("failed", false, &none), Hold::Held { .. }));
    assert_eq!(f.held().len(), 1, "only that one was written");
    assert_eq!(h("done", false, &json!({})), Hold::Free, "quiet hours off");
    let day = json!({ "quietHours": { "from": "08:00", "to": "09:00" } });
    assert_eq!(h("done", false, &day), Hold::Free, "outside the window");
    assert_eq!(f.held().len(), 1);
}

#[test]
fn an_alert_that_cannot_be_held_is_sent() {
    let f = Fix::new("unwritten");
    // a folder where the file goes: it cannot be written
    fs::create_dir(f.paths.held()).unwrap();
    let h = hold_alert(&f.cx(), &quiet(), "done", "t", 0, None, false);
    assert_eq!(h, Hold::Unwritten);
    assert_eq!(
        h.report().unwrap(),
        "phone: could not hold (quiet hours) - sent"
    );
    assert_eq!(h.error(), None);
}

#[test]
fn the_window_end_is_shown_with_the_cultures_separator() {
    let f = Fix::new("culture");
    let mut c = Culture::invariant();
    c.time_sep = ".".into();
    let cx = Ctx {
        culture: &c,
        ..f.cx()
    };
    let h = hold_alert(&cx, &quiet(), "done", "t", 0, None, false);
    assert_eq!(
        h,
        Hold::Held {
            until: "07.00".into()
        }
    );
}

#[test]
fn a_seq_that_is_no_number_holds_nothing() {
    let f = Fix::new("badseq");
    let job = json!({ "seq": "abc" });
    assert!(!add_held(&f.cx(), "done", "t", 0, Some(&job), f.now));
    assert!(f.held().is_empty());
    // a seq that is not truthy, and no job, are null
    assert!(add_held(
        &f.cx(),
        "done",
        "t",
        0,
        Some(&json!({ "seq": 0 })),
        f.now
    ));
    assert!(add_held(&f.cx(), "done", "t", 0, None, f.now));
    for l in f.held() {
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!((&v["seq"], &v["title"]), (&Value::Null, &Value::Null));
    }
}

#[test]
fn the_text_is_cut_to_300_without_splitting_an_emoji_and_the_file_to_200_lines() {
    let f = Fix::new("cap");
    let text = format!("{}{}", "x".repeat(299), "\u{1F600}");
    assert!(add_held(&f.cx(), "done", &text, 0, None, f.now));
    let v: Value = serde_json::from_str(&f.held()[0]).unwrap();
    assert_eq!(v["text"].as_str().unwrap(), "x".repeat(299));
    let many: Vec<String> = (0..200).map(|n| format!("{{\"n\":{n}}}")).collect();
    fs::write(f.paths.held(), many.join("\n") + "\n\n").unwrap();
    assert!(add_held(&f.cx(), "done", "last", 0, None, f.now));
    let kept = f.held();
    assert_eq!(kept.len(), 200);
    assert_eq!(kept[0], r#"{"n":1}"#, "the oldest went");
    assert!(kept[199].contains("last"));
    assert!(fs::read_to_string(f.paths.held()).unwrap().ends_with("}\n"));
}

#[test]
fn items_come_oldest_first_and_unreadable_ones_are_skipped() {
    let f = Fix::new("items");
    let p = f.put(
        "h.jsonl",
        &[
            &item("2026-10-15T10:00:00.0000000Z", "done", "b").to_string(),
            "",
            "not json",
            r#"{"at":"2026-10-15T01:00:00.0000000Z","text":"no event"}"#,
            &item("2026-10-15T09:00:00.0000000Z", "failed", "a").to_string(),
            &item("garbage", "done", "first").to_string(),
            &item("2026-10-15T10:00:00.0000000Z", "done", "c").to_string(),
        ],
    );
    let texts: Vec<String> = held_items(&p, Flavour::Core, kst())
        .unwrap()
        .iter()
        .map(|i| i["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(texts, ["first", "a", "b", "c"]);
    assert!(
        held_items(&f.paths.held(), Flavour::Core, kst())
            .unwrap()
            .is_empty()
    );
}

fn text_of(items: &[Value], qh: Option<&QuietHours>, now: Instant) -> String {
    summary_text(items, qh, now, Flavour::Core, kst(), &Culture::invariant())
}

#[test]
fn the_summary_counts_in_first_seen_order_and_lists_each_alert() {
    let qh = gates::quiet_hours(&quiet()).unwrap();
    let mut a = item("2026-10-15T14:05:00.0000000Z", "done", "built");
    a["seq"] = json!(12);
    let items = [
        a,
        item("2026-10-15T15:30:00.0000000Z", "needs input", "which one?"),
        item("2026-10-15T16:00:00.0000000Z", "Done", "again"),
    ];
    let now = utc("2026-10-15T22:00:00Z");
    // 14:05Z is 23:05 in Seoul; the event keeps its own spelling in the line
    assert_eq!(
        text_of(&items, Some(&qh), now),
        "held 22:00-07:00: 2 done, 1 needs input\n\
         23:05 done \u{B7} #12 built\n\
         00:30 needs input \u{B7} which one?\n\
         01:00 Done \u{B7} again"
    );
    assert!(text_of(&items, None, now).starts_with("held in quiet hours: 2 done, 1 needs input\n"));
}

#[test]
fn the_summary_marks_yesterday_and_a_time_it_cannot_read() {
    let items = [
        item("2026-10-14T10:00:00.0000000Z", "done", "old"),
        item("nonsense", "done", "lost"),
        item("2026-10-15T10:00:00.0000000Z", "done", "fresh"),
    ];
    // exactly 24 h is not more than 24 h
    let now = utc("2026-10-15T10:00:00Z");
    assert_eq!(
        text_of(&items, None, now),
        "held in quiet hours: 3 done\n\
         19:00 done \u{B7} old\n\
         --:-- done \u{B7} lost\n\
         19:00 done \u{B7} fresh"
    );
    let later = utc("2026-10-15T10:00:01Z");
    assert!(text_of(&items, None, later).contains("19:00 (yesterday) done \u{B7} old"));
}

#[test]
fn the_summary_cuts_a_long_text_to_80_with_an_ellipsis() {
    let long = "w ".repeat(60);
    let items = [item("2026-10-15T10:00:00.0000000Z", "done", &long)];
    let t = text_of(&items, None, utc("2026-10-15T11:00:00Z"));
    let line = t.lines().nth(1).unwrap();
    // 79 characters, trimmed, and the ellipsis
    assert_eq!(
        line,
        format!("19:00 done \u{B7} {}\u{2026}", "w ".repeat(39) + "w")
    );
}

#[test]
fn the_summary_stops_at_700_characters_on_a_whole_line() {
    let items: Vec<Value> = (0..30)
        .map(|n| {
            item(
                "2026-10-15T10:00:00.0000000Z",
                "done",
                &format!("{n:02} {}", "z".repeat(70)),
            )
        })
        .collect();
    let t = text_of(&items, None, utc("2026-10-15T11:00:00Z"));
    assert!(units(&t) <= 700, "{}", units(&t));
    let shown = t.lines().count() - 2;
    let left = 30 - shown;
    assert!(shown > 0 && left > 0);
    assert_eq!(
        t.lines().last().unwrap(),
        format!("\u{2026} and {left} more (data/logs/alerts.log)")
    );
    // the lines that were shown fit with no tail at all
    let again = text_of(&items[..shown], None, utc("2026-10-15T11:00:00Z"));
    assert!(!again.contains("more (data"));
    assert!(units(&again) <= 700);
}

fn pushed(sent: bool, error: Option<&str>) -> Pushed {
    Pushed {
        sent,
        last_error: error.map(str::to_string),
    }
}

/// Runs a summary whose send is answered `r`; what it was asked is kept.
fn run(f: &Fix, force: bool, tried: &mut Option<Instant>, r: Pushed) -> (bool, Vec<String>) {
    let asked = std::cell::RefCell::new(Vec::new());
    let sending = Cell::new(false);
    let mut r = Some(r);
    let got = held_summary(&f.cx(), &json!({}), force, tried, &sending, &mut |t| {
        asked.borrow_mut().push(t.to_string());
        // the flag is set for the send, and only for it
        assert!(sending.get());
        r.take().unwrap()
    });
    assert!(!sending.get());
    (got, asked.take())
}

fn one(text: &str) -> String {
    item("2026-10-15T10:00:00.0000000Z", "done", text).to_string()
}

#[test]
fn a_summary_that_went_deletes_its_claim() {
    let f = Fix::new("sent");
    f.put("held.jsonl", &[&one("a"), &one("b")]);
    let mut tried = Some(f.now - TimeDelta::minutes(30));
    let (got, asked) = run(&f, false, &mut tried, pushed(true, None));
    assert!(got);
    assert!(asked[0].starts_with("held in quiet hours: 2 done\n"));
    assert_eq!(tried, None);
    assert!(!f.paths.held().exists());
    assert!(
        !Path::new(&f.paths.data)
            .join("held-abcdefgh.sending")
            .exists()
    );
}

#[test]
fn a_summary_shown_at_the_pc_or_with_no_phone_went_too() {
    for why in [AT_THE_PC, "No phone channel set up"] {
        let f = Fix::new("shown");
        f.put("held.jsonl", &[&one("a")]);
        let (got, _) = run(&f, false, &mut None, pushed(false, Some(why)));
        assert!(got, "{why}");
        assert!(!f.paths.held().exists());
    }
}

#[test]
fn a_push_that_failed_puts_its_lines_back_in_front_and_waits_5_minutes() {
    let f = Fix::new("failed");
    f.put("held.jsonl", &[&one("old")]);
    let mut tried = None;
    let sending = Cell::new(false);
    let cx = f.cx();
    let mut send = |_: &str| {
        // held since the claim: the file is there again, with this
        assert!(!f.paths.held().exists());
        f.put("held.jsonl", &[&one("new")]);
        pushed(false, Some("ntfy: HTTP 500"))
    };
    assert!(!held_summary(
        &cx,
        &json!({}),
        false,
        &mut tried,
        &sending,
        &mut send
    ));
    assert_eq!(tried, Some(f.now));
    let texts: Vec<String> = f
        .held()
        .iter()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["text"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(texts, ["old", "new"]);
    assert!(
        !Path::new(&f.paths.data)
            .join("held-abcdefgh.sending")
            .exists()
    );
    // under 5 minutes later it is not tried; at 5 or with force it is
    for (ago, force, asks) in [(4, false, 0), (5, false, 1), (1, true, 1)] {
        let mut tried = Some(f.now - TimeDelta::minutes(ago));
        let (_, asked) = run(&f, force, &mut tried, pushed(false, Some("again")));
        assert_eq!(asked.len(), asks, "{ago} {force}");
    }
}

#[test]
fn nothing_is_sent_inside_quiet_hours_or_while_a_summary_is_going() {
    let f = Fix::new("not-now");
    f.put("held.jsonl", &[&one("a")]);
    let sending = Cell::new(false);
    let mut never = |_: &str| -> Pushed { panic!("asked") };
    // 23:00 in Seoul is inside 22:00-07:00
    assert!(!held_summary(
        &f.cx(),
        &quiet(),
        true,
        &mut None,
        &sending,
        &mut never
    ));
    sending.set(true);
    assert!(!held_summary(
        &f.cx(),
        &json!({}),
        true,
        &mut None,
        &sending,
        &mut never
    ));
    assert!(f.paths.held().exists());
    // and nothing held is nothing to send
    fs::remove_file(f.paths.held()).unwrap();
    sending.set(false);
    assert!(!held_summary(
        &f.cx(),
        &json!({}),
        true,
        &mut None,
        &sending,
        &mut never
    ));
}

#[test]
fn a_file_with_no_alert_in_it_is_dropped_without_a_try() {
    let f = Fix::new("empty");
    f.put("held.jsonl", &["not json"]);
    let mut tried = None;
    let (got, asked) = run(&f, false, &mut tried, pushed(true, None));
    assert!(!got && asked.is_empty());
    assert_eq!(tried, None);
    assert!(!f.paths.held().exists());
    assert!(
        !Path::new(&f.paths.data)
            .join("held-abcdefgh.sending")
            .exists()
    );
}

#[test]
fn a_claim_older_than_10_minutes_comes_back_in_front() {
    let f = Fix::new("stale");
    let old = f.put("held-zzzzzzzz.sending", &[&one("died")]);
    let fresh = f.put("held-yyyyyyyy.sending", &[&one("busy")]);
    f.put("held.jsonl", &[&one("since")]);
    let age = |p: &Path, minutes: i64| {
        fs::OpenOptions::new()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(SystemTime::from(f.now - TimeDelta::minutes(minutes)))
            .unwrap();
    };
    age(&old, 11);
    age(&fresh, 9);
    assert_eq!(stale_sending(&f.paths, f.now), std::slice::from_ref(&old));
    let asked = std::cell::RefCell::new(String::new());
    let mut tried = None;
    let sending = Cell::new(false);
    held_summary(&f.cx(), &json!({}), false, &mut tried, &sending, &mut |t| {
        *asked.borrow_mut() = t.to_string();
        // the claim's age is its own, not the file's
        let claim = Path::new(&f.paths.data).join("held-abcdefgh.sending");
        let mtime = Instant::from(fs::metadata(&claim).unwrap().modified().unwrap());
        assert!((f.now - mtime).abs() < TimeDelta::seconds(1));
        pushed(true, None)
    });
    // the stale one first, then what was held since: 2 alerts, and the busy
    // claim's alert is not in it
    let asked = asked.take();
    assert!(
        asked.starts_with("held in quiet hours: 2 done\n"),
        "{asked}"
    );
    assert!(asked.find("died").unwrap() < asked.find("since").unwrap());
    assert!(!asked.contains("busy"));
    assert!(!old.exists() && fresh.exists());
}
