//! Get-ChatqIdleSeconds for the system (spec 3.6): the seconds since the
//! last keyboard or mouse input in this login session, or None when that
//! cannot be told. It only asks; it injects nothing.

use chatq_core::time::Flavour;

/// Windows: `GetLastInputInfo` against `GetTickCount`, the subtraction
/// unsigned so it holds past 49.7 days of uptime (the PowerShell does it in
/// C# for the same reason). A false return is None, as PowerShell's `-1` is
/// `$null`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn seconds(_fl: Flavour) -> Option<f64> {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut li = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: li is a valid LASTINPUTINFO with its size set.
    if !unsafe { GetLastInputInfo(&mut li) }.as_bool() {
        return None;
    }
    // SAFETY: no arguments, no pointers.
    let now = unsafe { GetTickCount() };
    Some(f64::from(now.wrapping_sub(li.dwTime)) / 1000.0)
}

/// macOS: `ioreg -c IOHIDSystem`, parsed by chatq-core's
/// [idle::idle_seconds](chatq_core::idle::idle_seconds). Any error is None.
#[cfg(target_os = "macos")]
pub fn seconds(fl: Flavour) -> Option<f64> {
    use std::process::{Command, Stdio};
    let out = Command::new("ioreg")
        .args(["-c", "IOHIDSystem"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    chatq_core::idle::idle_seconds(&String::from_utf8_lossy(&out.stdout), fl)
}

/// Any other system has no idle clock (chatqd builds for Windows and macOS).
#[cfg(not(any(windows, target_os = "macos")))]
pub fn seconds(_fl: Flavour) -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real clock answers with a non-negative number of seconds, or None
    /// where the system will not say (a service session); never a panic.
    #[test]
    fn the_system_answers_a_number_or_nothing() {
        if let Some(s) = seconds(Flavour::Core) {
            assert!(s >= 0.0 && s.is_finite());
        }
    }
}
