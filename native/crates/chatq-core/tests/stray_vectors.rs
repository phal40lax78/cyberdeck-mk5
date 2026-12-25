//! native/vectors/stray.json: [Clear-ChatqStrayFiles](src/queue.ps1) under
//! each PowerShell, answered by chatq_core::stray::sweep. A case describes
//! the queue folder (files with their creation and write times, a folder's
//! the same) and the prompts held open; the answer is the paths removed and
//! every path left.
//!
//! Not in the vector (stray.rs's unit tests): a link `scan` is unsure of and
//! a reparse point, where Rust stops or never follows (SPEC M7 D1, D2).
//!
//! The editions agree on every case; the vector holds one answer for both.

mod common;

#[cfg(windows)]
mod windows_only {
    use super::common::{self, Case, Report};
    use chatq_core::paths::Paths;
    use chatq_core::stray;
    use chatq_core::time::Flavour;
    use chrono::{DateTime, Utc};
    use serde_json::{Value, json};
    use std::fs::{self, File, FileTimes};
    use std::io::Write;
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    /// The pass's clock, `-Now` of the generator.
    const NOW: &str = "2026-10-19T20:30:15.0000000Z";

    /// FILE_FLAG_BACKUP_SEMANTICS: only a folder needs it to be opened.
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    /// FILE_WRITE_ATTRIBUTES
    const WRITE_ATTRIBUTES: u32 = 0x100;
    /// FILE_ATTRIBUTE_HIDDEN
    const HIDDEN: u32 = 0x2;

    fn text<'a>(v: &'a Value, key: &str) -> &'a str {
        v[key].as_str().unwrap_or_default()
    }

    /// `[Array]::Sort(.., [StringComparer]::Ordinal)`: by UTF-16 code unit.
    fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
        a.encode_utf16().cmp(b.encode_utf16())
    }

    fn windows(name: &str) -> String {
        name.replace('/', "\\")
    }

    fn ago(now: SystemTime, minutes: Value) -> SystemTime {
        now - Duration::from_secs(minutes.as_u64().expect("minutes") * 60)
    }

    fn times(created: SystemTime, written: SystemTime) -> FileTimes {
        FileTimes::new().set_created(created).set_modified(written)
    }

    /// Every path under `root` by its name with `/` between, a folder with a
    /// `/` after it, sorted ordinally.
    fn read_tree(root: &Path) -> Vec<String> {
        fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    out.push(format!("{rel}{name}/"));
                    walk(&e.path(), &format!("{rel}{name}/"), out);
                } else {
                    out.push(format!("{rel}{name}"));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, "", &mut out);
        out.sort_by(|a, b| ordinal(a, b));
        out
    }

    /// One case under one flavour, as the vector's answer.
    fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
        let input = &case.input;
        let _ = fs::remove_dir_all(root);
        fs::create_dir_all(root).unwrap();
        let p = Paths::new(root.to_str().unwrap());
        let q = std::path::absolute(p.queue_dir()).unwrap();
        let now: SystemTime = DateTime::parse_from_rfc3339(NOW)
            .unwrap()
            .with_timezone(&Utc)
            .into();
        if input["noQueue"] != true {
            fs::create_dir_all(&q).unwrap();
        }
        let entries = input["queue"].as_array().cloned().unwrap_or_default();
        let (dirs, files): (Vec<&Value>, Vec<&Value>) =
            entries.iter().partition(|e| text(e, "name").ends_with('/'));
        for e in &dirs {
            fs::create_dir_all(q.join(windows(text(e, "name").trim_end_matches('/')))).unwrap();
        }
        for e in &files {
            let path = q.join(windows(text(e, "name")));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut open = fs::OpenOptions::new();
            open.write(true).create_new(true);
            if e["hidden"] == true {
                open.attributes(HIDDEN);
            }
            let bytes = if text(e, "hex").is_empty() {
                text(e, "text").as_bytes().to_vec()
            } else {
                common::hex(text(e, "hex"))
            };
            open.open(&path).unwrap().write_all(&bytes).unwrap();
        }
        // files first, then folders deepest first: writing to a folder moves
        // its own times
        for e in &files {
            let path = q.join(windows(text(e, "name")));
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(times(
                    ago(now, e["created"].clone()),
                    ago(now, e["written"].clone()),
                ))
                .unwrap();
        }
        let mut dirs = dirs;
        dirs.sort_by_key(|e| std::cmp::Reverse(text(e, "name").len()));
        for e in dirs {
            let path = q.join(windows(text(e, "name").trim_end_matches('/')));
            File::options()
                .access_mode(WRITE_ATTRIBUTES)
                .custom_flags(BACKUP_SEMANTICS)
                .open(&path)
                .unwrap()
                .set_times(times(
                    ago(now, e["created"].clone()),
                    ago(now, e["written"].clone()),
                ))
                .unwrap();
        }
        // names held open with no sharing for the whole call
        let held: Vec<File> = input["lock"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                let path = q.join(windows(l.as_str().unwrap_or_default()));
                File::options()
                    .read(true)
                    .share_mode(0)
                    .open(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            })
            .collect();
        let swept = stray::sweep(&p, now, 24, fl);
        drop(held);

        let prefix = format!("{}\\", q.to_string_lossy().trim_end_matches('\\'));
        let mut removed: Vec<String> = swept
            .removed
            .iter()
            .map(|r| {
                let r: &PathBuf = r;
                r.to_string_lossy()
                    .strip_prefix(&prefix)
                    .unwrap_or_else(|| panic!("{}: {} outside the queue", case.name, r.display()))
                    .replace('\\', "/")
            })
            .collect();
        removed.sort_by(|a, b| ordinal(a, b));
        let left = if q.exists() {
            read_tree(&q)
        } else {
            Vec::new()
        };
        // PowerShell's `catch { return @() }` is silent; Rust says why
        let locked = input["lock"].as_array().is_some_and(|l| !l.is_empty());
        assert_eq!(
            swept.stopped.is_some(),
            locked,
            "{}: stopped {:?}",
            case.name,
            swept.stopped
        );
        json!({ "removed": removed, "left": left })
    }

    #[test]
    fn every_case_says_what_powershell_said() {
        let base = std::path::absolute(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/stray"),
        )
        .unwrap();
        let mut report = Report::new("stray.json");
        for (n, case) in common::load("stray").iter().enumerate() {
            for fl in case.flavours() {
                let answer = run(
                    case,
                    &base.join(format!("c{n}-{}", common::edition(fl))),
                    fl,
                );
                report.check_ordered(case, fl, &answer);
            }
        }
        report.finish();
    }
}
