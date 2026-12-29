//! What outlived the overlay's PowerShell steps: the removal of the files a
//! killed host left of them ([sweep]), how long a read on a thread
//! of its own may take ([STEP_MAX]) and the process table as a job's args
//! carry it ([procs_arg]).

use crate::paths::OverlayPaths;
use crate::types::Proc;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

/// How long a read may take before it counts as hung (a read that blocks, a
/// handle that will not say): the scan, the card reads and the act lane's
/// jobs.
pub const STEP_MAX: Duration = Duration::from_secs(30);

/// FILETIME at 1970-01-01, in 100 ns.
const FILETIME_UNIX: u64 = 116_444_736_000_000_000;

/// The step files a gone collector of an older
/// version left, removed: `ostep-<pid>-<n>`'s In
/// and Out, and the `.tmp` either is written through, of every pid `alive`
/// says no process has. `own`'s are removed too, as a gone collector's
/// whose pid this one was given: none is this collector's own. What it removed, by path.
pub fn sweep(paths: &OverlayPaths, own: u32, alive: impl Fn(u32) -> bool) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(paths.core.native_dir()) else {
        return Vec::new();
    };
    let mut gone = Vec::new();
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(step_pid) else {
            continue;
        };
        if (pid == own || !alive(pid)) && std::fs::remove_file(e.path()).is_ok() {
            gone.push(e.path());
        }
    }
    gone.sort();
    gone
}

/// The collector pid of a step file's name, `ostep-<pid>-<n>.in.json` or
/// `.out.json`, either with `.tmp` after; None for any other name.
fn step_pid(name: &str) -> Option<u32> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (pid, rest) = name.strip_prefix("ostep-")?.split_once('-')?;
    let rest = rest.strip_suffix(".tmp").unwrap_or(rest);
    let n = rest
        .strip_suffix(".in.json")
        .or_else(|| rest.strip_suffix(".out.json"))?;
    if !digits(pid) || !digits(n) {
        return None;
    }
    pid.parse().ok()
}

/// A FILETIME as an ISO UTC time, 7 digits of the second: the `o` form
/// every edition of PowerShell reads back the same.
pub fn iso(ft: u64) -> Option<String> {
    let since = ft.checked_sub(FILETIME_UNIX)?;
    let at = chrono::DateTime::from_timestamp((since / 10_000_000) as i64, 0)?;
    Some(format!(
        "{}.{:07}Z",
        at.format("%Y-%m-%dT%H:%M:%S"),
        since % 10_000_000
    ))
}

/// The process table a step is fed in place of its own (no C# compile, no
/// WMI query): the claude and node processes, each with its parent, name
/// and start, which is all the liveness test reads.
pub fn procs_arg(table: &[Proc]) -> Value {
    Value::Array(
        table
            .iter()
            .filter(|p| crate::sys::procs::is_claude_or_node(&p.name))
            .map(|p| {
                json!({
                    "pid": p.pid, "parent": p.parent, "name": p.name,
                    "start": p.created.and_then(iso),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_takes_the_step_files_of_gone_collectors_and_no_other() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-ostep/sweep");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("native")).unwrap();
        let p = OverlayPaths::from_data(d.join("data").to_str().unwrap());
        let names = [
            "ostep-10-1.in.json",
            "ostep-10-2.out.json.tmp",
            "ostep-20-1.in.json",
            "ostep-20-1.out.json",
            "ostep-30-4.out.json",
            "ostep-x-1.in.json",
            "ostep-10-1.json",
            "step-1.in.json",
            "overlay-carry-look.clixml",
        ];
        for n in names {
            std::fs::write(p.core.native_file(n), "{}").unwrap();
        }
        // 10 gone, 20 alive, 30 this collector's own pid, a gone one's reused
        let gone = sweep(&p, 30, |pid| pid == 20 || pid == 30);
        let gone: Vec<String> = gone
            .iter()
            .map(|g| g.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            gone,
            [
                "ostep-10-1.in.json",
                "ostep-10-2.out.json.tmp",
                "ostep-30-4.out.json"
            ]
        );
        for n in &names[2..4] {
            assert!(p.core.native_file(n).exists(), "{n}");
        }
        for n in &names[5..] {
            assert!(p.core.native_file(n).exists(), "{n}");
        }
        // no native folder yet: nothing to sweep
        assert!(sweep(&OverlayPaths::from_data("no-such-folder-x"), 1, |_| false).is_empty());
    }
}
