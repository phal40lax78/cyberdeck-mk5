//! The auto scan's markers in data/auto, one file per cut-off
//! ([Get-ChatqCutKey](src/queue.ps1)): the exclusive create of
//! [New-ChatqAutoMarker](src/auto-continue.ps1), its rewrite
//! ([Set-ChatqAutoMarker](src/auto-continue.ps1)), the prune of
//! [Get-ChatqAutoMarkers](src/auto-continue.ps1) `-Prune` and the read of
//! the bodies. The overlay collector's `marks` re-exports them, and keeps the
//! reset ask's own readers and writers. A read does not prune: a file over 8 days
//! old is only not read.

use crate::fsx::list_dir;
use crate::fsx::{read_json, save_text};
use crate::json::{ieq, to_pretty, truthy};
use crate::live::types::CiMap;
use crate::time::{Flavour, Instant};
use chrono::Duration;
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

/// `$script:ChatqAutoMarkerDays`: a marker over this many days old is no
/// cut-off still asked about or continued.
pub const MARK_DAYS: i64 = 8;

pub static MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9A-Za-z-]+_[0-9A-Za-z-]+$").expect("ask mark"));

/// Every `<dir>/<key><ext>` that is a file and not over 8 days old, as
/// `(key, path, write time)`. A file whose time cannot be read is kept.
pub fn walk(dir: &Path, ext: &str, now: Instant) -> Vec<(String, PathBuf, SystemTime)> {
    let mut out = Vec::new();
    let Ok(rd) = list_dir(dir) else {
        return out;
    };
    let old = now - Duration::days(MARK_DAYS);
    for f in rd {
        if !f.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let name = f.file_name().to_string_lossy().into_owned();
        let (stem, e) = match name.rfind('.') {
            Some(i) => (&name[..i], &name[i..]),
            None => (name.as_str(), ""),
        };
        if !ieq(e, ext) {
            continue;
        }
        let wrote = f.metadata().and_then(|m| m.modified()).ok();
        if wrote.is_some_and(|w| chrono::DateTime::<chrono::Utc>::from(w) < old) {
            continue;
        }
        out.push((
            stem.to_string(),
            f.path(),
            wrote.unwrap_or_else(SystemTime::now),
        ));
    }
    out
}
/// What [Get-ChatqAutoMarkers](src/auto-continue.ps1) does with `-Prune`,
/// the scan's own, before it reads: every `*.json` over 8 days old
/// (`LastWriteTimeUtc`, case-blind extension, any name) deleted, `.shown`
/// ones left. How many went. [walk] and [bodies] stay read-only.
pub fn prune_markers(dir: &Path, now: Instant) -> usize {
    prune_exts(dir, now, &[".json"])
}

pub fn prune_exts(dir: &Path, now: Instant, exts: &[&str]) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let old = now - Duration::days(MARK_DAYS);
    let mut gone = 0;
    for f in rd.flatten() {
        if !f.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let name = f.file_name().to_string_lossy().into_owned();
        let ext = name.rfind('.').map_or("", |i| &name[i..]);
        if !exts.iter().any(|x| ieq(ext, x)) {
            continue;
        }
        let wrote = f.metadata().and_then(|m| m.modified()).ok();
        if wrote.is_some_and(|w| chrono::DateTime::<chrono::Utc>::from(w) < old)
            && fs::remove_file(f.path()).is_ok()
        {
            gone += 1;
        }
    }
    gone
}

/// `$Key -cnotmatch '^[0-9A-Za-z-]+_[0-9A-Za-z-]+$'` negated: a cut-off's
/// key. .NET's `$` also matches before one final `\n`, so a key ending in
/// one fits, as it does there.
pub fn marker_key(k: &str) -> bool {
    MARK.is_match(k.strip_suffix('\n').unwrap_or(k))
}
/// [New-ChatqAutoMarker](src/auto-continue.ps1): the one marker of a
/// cut-off, `<dir>/<key>.json` of `fields`, made with `CreateNew`: Ok(true)
/// when this caller made it, Ok(false) for a key that does not fit and for
/// one already there (an ask's answer counts), so only one caller queues.
/// Err where PowerShell throws: the folder that cannot be made, or the body
/// that cannot be written (the empty file stays).
pub fn new_marker(dir: &Path, key: &str, fields: &Value) -> Result<bool, String> {
    if !marker_key(key) {
        return Ok(false);
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let Ok(mut f) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(format!("{key}.json")))
    else {
        return Ok(false);
    };
    f.write_all(to_pretty(fields).as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// [Set-ChatqAutoMarker](src/auto-continue.ps1): what became of the
/// cut-off's job, written over `<dir>/<key>.json` ([save_text]). A failure
/// is not told.
pub fn set_marker(dir: &Path, key: &str, fields: &Value) {
    let _ = save_text(&dir.join(format!("{key}.json")), &to_pretty(fields));
}
/// [Get-ChatqAutoMarkers](src/auto-continue.ps1): every `*.json` by its base
/// name, whatever the name, as its body read. One that cannot be read or
/// parsed counts all the same - `{ at: null }` - as one caught mid-write.
pub fn bodies(dir: &Path, now: Instant, fl: Flavour) -> CiMap<Value> {
    let mut out = CiMap::new();
    for (k, p, _) in walk(dir, ".json", now) {
        let body = read_json(&p, fl)
            .filter(|v| truthy(Some(v)))
            .unwrap_or_else(|| json!({ "at": null }));
        out.insert(k, body);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as Dur;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/autoscan-marks")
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

    fn text(d: &Path, name: &str) -> String {
        fs::read_to_string(d.join(name)).expect("a file")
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
        set_marker(&d, "x", &json!({ "error": "e" }));
        assert!(d.join("x.json").exists());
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
    }

    #[test]
    fn never_deletes() {
        let d = dir("keep");
        put(&d, "a_old.json", "{}", 30);
        let _ = bodies(&d, now(), Flavour::Core);
        assert!(d.join("a_old.json").exists());
    }
}
