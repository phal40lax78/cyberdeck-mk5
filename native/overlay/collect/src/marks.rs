//! The one shared reader of data/auto: the files the reset ask
//! and auto-continue's automatic mode leave there, one per cut-off
//! ([Get-ChatqCutKey](src/queue.ps1)). The ask reads the keys
//! ([keys], [Read-ChatqAskState](src/queue.ps1)); auto-continue reads the
//! bodies ([bodies], [Get-ChatqAutoMarkers](src/auto-continue.ps1)). A read
//! does not prune: a file over 8 days old is only not read. The Rust host's
//! look deletes them ([prune]), as PowerShell's does; the `.shown` ones it
//! writes ([add_shown]) when it announces an ask. What the look-queue writes
//! here: the ask's answers ([save_answer]) and auto-continue's markers
//! ([new_marker], [set_marker]), whose own prune is [prune_markers].

use crate::types::{CiMap, CiSet};
use chatq_core::json::{ieq, to_pretty};
use chatq_core::time::{Instant, stamp_utc};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;

// The markers' own reads and writes - `walk`, `prune_markers`, `marker_key`,
// `new_marker`, `set_marker` and `bodies` - are chatq-core's, which chatqd's
// auto scan uses too; the reset ask's are below.
pub use chatq_core::autoscan::marks::{
    MARK, bodies, marker_key, new_marker, prune_exts, prune_markers, set_marker, walk,
};

/// What [Read-ChatqAskMarks](src/queue.ps1) does without `-NoPrune`, the
/// host's own look alone: every `.json` and `.shown` file over 8 days old
/// (`LastWriteTimeUtc`, case-blind extension, any name) deleted. How many
/// went.
pub fn prune(dir: &Path, now: Instant) -> usize {
    prune_exts(dir, now, &[".json", ".shown"])
}

/// [Save-ChatqAskAnswer](src/queue.ps1): what was said about cut-offs, one
/// `<dir>/<key>.json` each - `at`, `answer`, `source`, `seq` (the key's in
/// `seqs`, else none), then the key's `extra` fields not already there.
/// `CreateNew`: one already there was answered first and is left as it is.
/// The keys written or found answered; a key that does not fit is skipped,
/// and none go where the folder cannot be made. Never fails.
pub fn save_answer(
    dir: &Path,
    keys: &[String],
    answer: &str,
    source: &str,
    seqs: &CiMap<Vec<i64>>,
    extra: &CiMap<Map<String, Value>>,
    now: Instant,
) -> Vec<String> {
    let mut out = Vec::new();
    if fs::create_dir_all(dir).is_err() {
        return out;
    }
    for k in keys {
        if !marker_key(k) {
            continue;
        }
        let p = dir.join(format!("{k}.json"));
        let mut o = Map::new();
        o.insert("at".into(), stamp_utc(now).into());
        o.insert("answer".into(), answer.into());
        o.insert("source".into(), source.into());
        o.insert(
            "seq".into(),
            json!(seqs.get(k).cloned().unwrap_or_default()),
        );
        if let Some(x) = extra.get(k) {
            for (n, v) in x {
                if !o.keys().any(|have| ieq(have, n)) {
                    o.insert(n.clone(), v.clone());
                }
            }
        }
        let text = to_pretty(&Value::Object(o));
        let made = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
            .and_then(|mut f| f.write_all(text.as_bytes()));
        if made.is_ok() || p.exists() {
            out.push(k.clone());
        }
    }
    out
}

/// [Add-ChatqAskShown](src/queue.ps1): an empty `<dir>/<key>.shown` for each
/// key that fits a cut-off's key (case-sensitive), made only where there is
/// none (`CreateNew`). Never fails; the folder is made when it is missing.
pub fn add_shown(dir: &Path, keys: &[String]) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    for k in keys {
        if !MARK.is_match(k) {
            continue;
        }
        let _ = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(format!("{k}.shown")));
    }
}

/// [Read-ChatqAskState](src/queue.ps1) `-NoPrune`: the key of every
/// `<dir>/<key><ext>` (`.json` or `.shown`) not over 8 days old that fits a
/// cut-off's key, as a set.
pub fn keys(dir: &Path, ext: &str, now: Instant) -> CiSet {
    let mut out = CiSet::new();
    if !(ieq(ext, ".json") || ieq(ext, ".shown")) {
        return out;
    }
    for (k, _, _) in walk(dir, ext, now) {
        if MARK.is_match(&k) {
            out.insert(k, ());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;
    use std::path::PathBuf;
    use std::time::Duration as Dur;
    use std::time::SystemTime;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-marks")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("a folder");
        d
    }

    fn put(d: &Path, name: &str, body: &str, age_days: u64) {
        let p = d.join(name);
        fs::write(&p, body).expect("a file");
        let fh = fs::OpenOptions::new().write(true).open(&p).expect("open");
        fh.set_modified(SystemTime::now() - Dur::from_secs(age_days * 86_400 + 60))
            .expect("mtime");
    }

    fn now() -> Instant {
        chrono::Utc::now()
    }

    #[test]
    fn walk_skips_old_and_dirs() {
        let d = dir("walk");
        put(&d, "a_1.json", "{}", 0);
        put(&d, "a_old.json", "{}", 9);
        put(&d, "a_2.txt", "{}", 0);
        fs::create_dir_all(d.join("a_dir.json")).expect("a folder");
        let mut k: Vec<String> = walk(&d, ".json", now()).into_iter().map(|x| x.0).collect();
        k.sort();
        assert_eq!(k, ["a_1"]);
        assert!(walk(&d.join("none"), ".json", now()).is_empty());
    }

    #[test]
    fn keys_regex_and_ask_marks_unchanged() {
        let d = dir("keys");
        put(&d, "aaa_u-1.json", "{}", 0);
        put(&d, "bbb_h1.shown", "{}", 0);
        put(&d, "bad.json", "{}", 0);
        put(&d, "a_b_c.json", "{}", 0);
        let mut j: Vec<String> = keys(&d, ".json", now())
            .keys()
            .map(str::to_string)
            .collect();
        j.sort();
        assert_eq!(j, ["aaa_u-1"]);
        assert_eq!(keys(&d, ".SHOWN", now()).len(), 1);
        assert!(keys(&d, ".txt", now()).is_empty());
        let a: Vec<String> = crate::restarts::ask_marks(&d, ".json", now())
            .keys()
            .map(str::to_string)
            .collect();
        assert_eq!(a, ["aaa_u-1"]);
    }

    #[test]
    fn bodies_bad_json_at_null() {
        let d = dir("bodies");
        put(&d, "a_1.json", r#"{"jobId":"j1"}"#, 0);
        put(&d, "a_2.json", "{not json", 0);
        put(&d, "weird name.json", "{}", 0);
        let b = bodies(&d, now(), Flavour::Core);
        assert_eq!(b.get("A_1").map(|v| v["jobId"].clone()), Some(json!("j1")));
        assert_eq!(b.get("a_2"), Some(&json!({ "at": null })));
        assert!(b.contains_key("weird name"));
    }

    fn text(d: &Path, name: &str) -> String {
        fs::read_to_string(d.join(name)).expect("a file")
    }

    #[test]
    fn marker_key_is_exact() {
        for k in ["aaa_u-1", "A-1_B-2", "a_b\n"] {
            assert!(marker_key(k), "{k:?}");
        }
        for k in [
            "", "ab", "_a", "a_", "a_b_c", "a__b", "a b_c", "\u{e9}_a", "a_b\n\n",
        ] {
            assert!(!marker_key(k), "{k:?}");
        }
    }

    #[test]
    fn save_answer_writes_in_order_and_keeps_the_first() {
        let d = dir("answer").join("auto");
        let keys: Vec<String> = ["aaa_u-1", "bad", "bbb_h1"].map(String::from).to_vec();
        let mut seqs = CiMap::new();
        seqs.insert("AAA_u-1", vec![3, 4]);
        let mut x = Map::new();
        x.insert("sessionId".into(), "s1".into());
        x.insert("AT".into(), "no".into());
        x.insert("why".into(), "restart".into());
        let mut extra = CiMap::new();
        extra.insert("aaa_u-1", x);
        let at = now();
        let got = save_answer(&d, &keys, "continue", "crash", &seqs, &extra, at);
        assert_eq!(got, ["aaa_u-1", "bbb_h1"]);
        let a: Value = serde_json::from_str(&text(&d, "aaa_u-1.json")).expect("json");
        assert_eq!(
            a,
            json!({ "at": stamp_utc(at), "answer": "continue", "source": "crash",
                    "seq": [3, 4], "sessionId": "s1", "why": "restart" })
        );
        let names: Vec<&str> = a
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(names, ["at", "answer", "source", "seq", "sessionId", "why"]);
        let b: Value = serde_json::from_str(&text(&d, "bbb_h1.json")).expect("json");
        assert_eq!(b["seq"], json!([]));
        assert!(!d.join("bad.json").exists());
        // answered before: left as it is, and still counted
        let again = save_answer(
            &d,
            &keys[..1],
            "leave",
            "overlay",
            &CiMap::new(),
            &CiMap::new(),
            at,
        );
        assert_eq!(again, ["aaa_u-1"]);
        assert_eq!(text(&d, "aaa_u-1.json").matches("continue").count(), 1);
    }

    #[test]
    fn save_answer_none_where_the_folder_cannot_be_made() {
        let d = dir("answer-blocked");
        put(&d, "auto", "a file, not a folder", 0);
        let keys = vec!["aaa_u-1".to_string()];
        let got = save_answer(
            &d.join("auto"),
            &keys,
            "leave",
            "overlay",
            &CiMap::new(),
            &CiMap::new(),
            now(),
        );
        assert!(got.is_empty());
    }

    #[test]
    fn new_marker_is_made_once() {
        let d = dir("new").join("auto");
        let f = json!({ "at": "t", "jobId": null, "seq": [] });
        assert_eq!(new_marker(&d, "aaa_u-1", &f), Ok(true));
        let first = text(&d, "aaa_u-1.json");
        assert_eq!(serde_json::from_str::<Value>(&first).expect("json"), f);
        assert_eq!(
            new_marker(&d, "aaa_u-1", &json!({ "at": "later" })),
            Ok(false)
        );
        assert_eq!(text(&d, "aaa_u-1.json"), first);
        // an answer of the ask is a marker made
        let ans = vec!["bbb_h1".to_string()];
        save_answer(
            &d,
            &ans,
            "leave",
            "overlay",
            &CiMap::new(),
            &CiMap::new(),
            now(),
        );
        assert_eq!(new_marker(&d, "bbb_h1", &f), Ok(false));
        assert!(text(&d, "bbb_h1.json").contains("\"leave\""));
        for k in ["", "ab", "a_b_c", "a b_c"] {
            assert_eq!(new_marker(&d, k, &f), Ok(false), "{k:?}");
        }
        assert!(!d.join("ab.json").exists());
    }

    #[test]
    fn new_marker_err_where_the_folder_cannot_be_made() {
        let d = dir("new-blocked");
        put(&d, "auto", "a file, not a folder", 0);
        assert!(new_marker(&d.join("auto"), "aaa_u-1", &json!({})).is_err());
    }

    #[test]
    fn set_marker_writes_over_and_swallows() {
        let d = dir("set").join("auto");
        assert_eq!(
            new_marker(&d, "aaa_u-1", &json!({ "jobId": null })),
            Ok(true)
        );
        set_marker(&d, "aaa_u-1", &json!({ "jobId": "j1", "seq": [7] }));
        let m: Value = serde_json::from_str(&text(&d, "aaa_u-1.json")).expect("json");
        assert_eq!(m, json!({ "jobId": "j1", "seq": [7] }));
        assert!(!d.join("aaa_u-1.json.tmp").exists());
        // no key check, as there: whatever the name, and made where missing
        set_marker(&d, "x", &json!({ "error": "e" }));
        assert!(d.join("x.json").exists());
        // a folder in the way: nothing told, nothing thrown
        fs::create_dir_all(d.join("y.json")).expect("a folder");
        set_marker(&d, "y", &json!({}));
        assert!(d.join("y.json").is_dir());
    }

    #[test]
    fn prune_markers_deletes_old_json_only() {
        let d = dir("prune-markers");
        put(&d, "a_old.json", "{}", 9);
        put(&d, "weird old.JSON", "{}", 30);
        put(&d, "a_new.json", "{}", 7);
        put(&d, "a_old.shown", "", 30);
        put(&d, "a_old.txt", "", 30);
        fs::create_dir_all(d.join("dir_old.json")).expect("a folder");
        assert_eq!(prune_markers(&d, now()), 2);
        assert!(!d.join("a_old.json").exists());
        assert!(!d.join("weird old.JSON").exists());
        for k in ["a_new.json", "a_old.shown", "a_old.txt", "dir_old.json"] {
            assert!(d.join(k).exists(), "{k}");
        }
        assert_eq!(prune_markers(&d.join("none"), now()), 0);
        // the look's own prune still takes .shown too
        assert_eq!(prune(&d, now()), 1);
        assert!(!d.join("a_old.shown").exists());
    }

    #[test]
    fn never_deletes() {
        let d = dir("keep");
        put(&d, "a_old.json", "{}", 30);
        let _ = bodies(&d, now(), Flavour::Core);
        let _ = keys(&d, ".json", now());
        assert!(d.join("a_old.json").exists());
    }
}
