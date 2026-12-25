//! native/vectors/jobs-attach.json: [Get-ChatqAttachments](src/queue.ps1) and
//! [Format-ChatqAttachSummary](src/queue.ps1) over a job's folder, answered by
//! chatq_core::attach. A case describes the folder (files of zeros, their
//! creation times, hidden and system attributes) and the culture's
//! separators; the answer is the files in order and the summary line.

mod common;

#[cfg(windows)]
mod windows_only {
    use super::common::{self, Case, Report};
    use chatq_core::attach::{list, summary};
    use chatq_core::culture::Culture;
    use serde_json::{Value, json};
    use std::fs::{self, File, FileTimes};
    use std::os::windows::fs::FileTimesExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, SystemTime};

    /// 2026-01-01 00:00:00 UTC, the generator's base for `at`.
    fn base() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600)
    }

    /// The base plus `ticks` of 100 ns, which may be negative.
    fn at(ticks: i64) -> SystemTime {
        let d = Duration::from_nanos(ticks.unsigned_abs() * 100);
        if ticks >= 0 { base() + d } else { base() - d }
    }

    /// The scratch folder, removed when dropped: a failed check panics before
    /// the end of the test, and each run left its 1.1 GB files behind.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> Scratch {
        let d =
            std::env::temp_dir().join(format!("chatq-jobs-attach-vectors-{}", std::process::id()));
        fs::create_dir_all(&d).expect("a scratch folder");
        Scratch(d)
    }

    /// A file of `size` zero bytes with the creation time `ticks`.
    fn make(path: &Path, size: u64, ticks: i64) {
        let f = File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
            .expect("a file");
        f.set_len(size).expect("its length");
        f.set_times(FileTimes::new().set_created(at(ticks)))
            .expect("its creation time");
    }

    /// Hidden (0x2) and system (0x4), as `attrib` sets them.
    fn attributes(path: &Path, bits: u32) {
        let mut c = Command::new("attrib");
        if bits & 0x2 != 0 {
            c.arg("+h");
        }
        if bits & 0x4 != 0 {
            c.arg("+s");
        }
        let st = c.arg(path).status().expect("attrib");
        assert!(st.success(), "attrib {}", path.display());
    }

    fn culture(v: &Value) -> (Culture, String) {
        let c = Culture {
            name: v["name"].as_str().expect("name").into(),
            time_sep: ":".into(),
            group_sep: v["groupSep"].as_str().expect("groupSep").into(),
            group_sizes: v["groupSizes"]
                .as_array()
                .expect("groupSizes")
                .iter()
                .map(|n| u32::try_from(n.as_u64().expect("size")).expect("u32"))
                .collect(),
        };
        (c, v["decimalSep"].as_str().expect("decimalSep").to_string())
    }

    fn build(root: &Path, case: &Case) -> PathBuf {
        let dir = root.join(case.input["id"].as_str().expect("id"));
        let files = case.input["files"].as_array().expect("files");
        match case.input["node"].as_str() {
            Some("file") => {
                let f = &files[0];
                make(
                    &dir,
                    f["size"].as_u64().unwrap_or(0),
                    f["at"].as_i64().unwrap_or(0),
                );
                let mut bits = 0u32;
                if f["hidden"].as_bool() == Some(true) {
                    bits |= 0x2;
                }
                if f["system"].as_bool() == Some(true) {
                    bits |= 0x4;
                }
                if bits != 0 {
                    attributes(&dir, bits);
                }
            }
            Some("folder") => {
                fs::create_dir_all(&dir).expect("the folder");
                for d in case.input["dirs"].as_array().expect("dirs") {
                    fs::create_dir_all(dir.join(d.as_str().expect("dir"))).expect("a dir");
                }
                let mut later = Vec::new();
                for f in files {
                    let p = dir.join(f["name"].as_str().expect("name"));
                    make(
                        &p,
                        f["size"].as_u64().unwrap_or(0),
                        f["at"].as_i64().unwrap_or(0),
                    );
                    let mut bits = 0u32;
                    if f["hidden"].as_bool() == Some(true) {
                        bits |= 0x2;
                    }
                    if f["system"].as_bool() == Some(true) {
                        bits |= 0x4;
                    }
                    if bits != 0 {
                        later.push((p, bits));
                    }
                }
                for (p, bits) in later {
                    attributes(&p, bits);
                }
            }
            _ => {}
        }
        dir
    }

    #[test]
    fn every_case_says_what_powershell_said() {
        let cases = common::load("jobs-attach");
        assert!(cases.len() >= 75, "cases: {}", cases.len());
        let root = scratch();
        let mut report = Report::new("jobs-attach.json");
        for (n, case) in cases.iter().enumerate() {
            let sub = root.0.join(format!("case{n}"));
            fs::create_dir_all(&sub).expect("a case folder");
            let dir = build(&sub, case);
            let (cul, dec) = culture(&case.input["culture"]);
            let got = list(&dir);
            let files: Vec<Value> = got
                .iter()
                .map(|a| json!({"name": a.name, "length": a.length}))
                .collect();
            // the summary is the product's (5.1) under Desktop, and pwsh 7's
            // rounding under Core: each answers its own edition's
            for fl in case.flavours() {
                let line = summary(&got, &cul, &dec, fl);
                report.check(case, fl, &json!({"files": files, "summary": line}));
            }
        }
        drop(root);
        report.finish();
    }
}
