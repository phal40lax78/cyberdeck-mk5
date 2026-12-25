//! What the host and the checker share from the shadow run that was: the
//! PowerShell edition's flavour ([flavour], [step_flavour]), a sample's step
//! figures ([step_times]), the checker's log and its lines ([Log],
//! [diff_line], [ps_private]) and the `o` stamp ([stamp]). The shadow run
//! itself - the collector beside the PowerShell host, `chatq-overlay
//! --shadow` - is gone with the PowerShell host.

use crate::diff::FieldDiff;
use crate::types::{Ctx, Pass, Seams};
use chatq_core::fsx;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The log's roll: past this it keeps its last [KEEP] bytes.
const ROLL: u64 = 1024 * 1024;
const KEEP: usize = 512 * 1024;
/// A value in a log line, cut past this many characters.
const CUT: usize = 300;

/// A sample's step figures, the H1 gate's: the median wall time (the upper
/// of two middles) and the most private bytes, of the steps given.
pub(crate) fn step_times(steps: &[(u64, u64)]) -> String {
    let mut ms: Vec<u64> = steps.iter().map(|s| s.0).collect();
    ms.sort_unstable();
    let med = ms.get(ms.len() / 2).copied().unwrap_or(0);
    let peak = steps.iter().map(|s| s.1).max().unwrap_or(0);
    format!("stepMs={med} stepPeak={peak} steps={}", steps.len())
}

/// The edition of the PowerShell that started this process: its date and
/// JSON rules are the ones overlay.json was made by. Desktop unless the
/// parent is pwsh.
pub(crate) fn flavour(seams: &Seams) -> Flavour {
    let me = std::process::id();
    let parent = (seams.procs)()
        .and_then(|t| {
            let pp = t.iter().find(|p| p.pid == me)?.parent;
            t.into_iter().find(|p| p.pid == pp)
        })
        .map(|p| p.name);
    flavour_of(parent.as_deref())
}

/// The edition of the PowerShell at `exe` (`--ps`), by its file name:
/// Core for a pwsh, as Resolve-ChatOverlayStepPs (removed in 0.12.0)
/// picked one where there is one.
pub(crate) fn step_flavour(exe: &str) -> Flavour {
    flavour_of(
        std::path::Path::new(exe)
            .file_stem()
            .and_then(|s| s.to_str()),
    )
}

fn flavour_of(parent: Option<&str>) -> Flavour {
    match parent {
        Some(n) if n.eq_ignore_ascii_case("pwsh") => Flavour::Core,
        _ => Flavour::Desktop,
    }
}

fn cut(v: &Option<Value>) -> String {
    let s = match v {
        Some(v) => v.to_string(),
        None => "(none)".into(),
    };
    if s.chars().count() > CUT {
        let mut t: String = s.chars().take(CUT).collect();
        t.push_str("...");
        t
    } else {
        s
    }
}

pub(crate) fn diff_line(d: &FieldDiff) -> String {
    format!("diff {} ps={} rust={}", d.path, cut(&d.ps), cut(&d.rust))
}

/// The PowerShell host's private bytes, `pid` being its snapshot's, from
/// the listing a pass took in the last minute for the leaks and memory (no
/// handle opened); None where none was taken or it is not there.
pub(crate) fn ps_private(ctx: &Ctx, pid: Option<i64>, p: &Pass) -> Option<u64> {
    if !crate::memory::within(ctx.sums.at, p.wall, chrono::TimeDelta::seconds(60)) {
        return None;
    }
    let pid = i32::try_from(pid?).ok()?;
    ctx.sums
        .sums
        .as_ref()?
        .values()
        .flat_map(|s| &s.procs)
        .find(|(i, _)| *i == pid)
        .map(|(_, b)| *b as u64)
}

/// A log, as Add-ChatqLogLine writes: an `o` stamp,
/// two spaces, the line; UTF-8, `\n`.
pub(crate) struct Log {
    path: PathBuf,
}

impl Log {
    pub(crate) fn new(path: &Path) -> Log {
        Log {
            path: path.to_path_buf(),
        }
    }

    pub(crate) fn line(&self, text: &str) {
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        roll(&self.path, ROLL, KEEP);
        let stamp = stamp(&chrono::Local::now());
        let _ = fsx::append(&self.path, &format!("{stamp}  {text}\n"));
    }
}

/// `(Get-Date).ToString('o')`: 7 digits of the second, which chrono's `%.f`
/// forms do not give.
pub(crate) fn stamp<Tz: chrono::TimeZone>(t: &chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    format!(
        "{}.{:07}{}",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.timestamp_subsec_nanos() % 1_000_000_000 / 100,
        t.format("%:z")
    )
}

/// Past `max` bytes the file keeps its last `keep`, from a line's start,
/// rewritten in place.
fn roll(path: &Path, max: u64, keep: usize) {
    if std::fs::metadata(path).map_or(true, |m| m.len() <= max) {
        return;
    }
    let Ok(b) = std::fs::read(path) else {
        return;
    };
    let from = b.len().saturating_sub(keep);
    let start = b[from..]
        .iter()
        .position(|&c| c == b'\n')
        .map_or(b.len(), |i| from + i + 1);
    let _ = std::fs::write(path, &b[start..]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_stamp_is_round_trip_o() {
        use chrono::TimeZone;
        let t = chrono::FixedOffset::east_opt(9 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 10, 23, 8, 5, 9)
            .unwrap()
            + chrono::Duration::nanoseconds(123_456_789);
        assert_eq!(stamp(&t), "2026-10-23T08:05:09.1234567+09:00");
    }

    #[test]
    fn the_flavour_is_the_parents() {
        assert_eq!(flavour_of(Some("pwsh")), Flavour::Core);
        assert_eq!(flavour_of(Some("PowerShell")), Flavour::Desktop);
        assert_eq!(flavour_of(None), Flavour::Desktop);
    }

    #[test]
    fn a_steps_flavour_is_its_exes() {
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(step_flavour(&format!("pwsh7{sep}pwsh.exe")), Flavour::Core);
        assert_eq!(
            step_flavour(&format!("v1.0{sep}powershell.exe")),
            Flavour::Desktop
        );
        assert_eq!(step_flavour("/usr/local/bin/pwsh"), Flavour::Core);
    }

    #[test]
    fn the_log_rolls_to_its_last_whole_lines() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-shadow-roll");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.log");
        std::fs::write(&p, "aaaa\nbbbb\ncccc\n").unwrap();
        roll(&p, 100, 8);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "aaaa\nbbbb\ncccc\n");
        roll(&p, 10, 8);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "cccc\n");
    }

    #[test]
    fn a_long_value_is_cut_in_the_log() {
        let d = FieldDiff {
            path: "rows[k].title".into(),
            ps: Some(json!("x".repeat(400))),
            rust: None,
            hold: crate::diff::HOLD,
        };
        let l = diff_line(&d);
        assert!(l.starts_with("diff rows[k].title ps=\"xxx"));
        assert!(l.ends_with("... rust=(none)"));
    }

    #[test]
    fn a_sample_gives_the_steps_median_and_peak() {
        assert_eq!(
            step_times(&[(900, 70), (1200, 90), (800, 60)]),
            "stepMs=900 stepPeak=90 steps=3"
        );
        assert_eq!(step_times(&[]), "stepMs=0 stepPeak=0 steps=0");
    }

    #[test]
    fn powershells_private_bytes_come_from_the_minutes_listing() {
        use crate::memory::{ProcBytes, reduce};
        let p = Pass::start(chrono::Utc::now(), chatq_core::time::Zone::Local);
        let mut ctx = Ctx::default();
        assert_eq!(ps_private(&ctx, Some(40), &p), None);
        let proc = |pid, name: &str, bytes| ProcBytes {
            pid,
            name: name.into(),
            bytes,
        };
        ctx.sums.sums = Some(reduce(&[
            proc(7, "Code", 9.0),
            proc(40, "powershell", 150e6),
        ]));
        ctx.sums.at = Some(p.wall - chrono::TimeDelta::seconds(59));
        assert_eq!(ps_private(&ctx, Some(40), &p), Some(150_000_000));
        assert_eq!(ps_private(&ctx, Some(41), &p), None);
        assert_eq!(ps_private(&ctx, None, &p), None);
        // a listing older than the minute is not this sample's
        ctx.sums.at = Some(p.wall - chrono::TimeDelta::seconds(61));
        assert_eq!(ps_private(&ctx, Some(40), &p), None);
    }
}
