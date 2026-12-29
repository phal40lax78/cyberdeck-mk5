//! What is left of the shadow run that was, the collector beside the
//! PowerShell host (`chatq-overlay --shadow`): the PowerShell edition's
//! flavour ([flavour], [step_flavour]) and the `o` stamp ([stamp]).

use crate::types::Seams;
use chatq_core::time::Flavour;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
