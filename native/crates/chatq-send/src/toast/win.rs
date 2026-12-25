//! The Windows toast (spec 3.6): the WinRT calls the PowerShell paths make,
//! on a thread of their own, and the spawn of the script they fall back to.
//! Neither is run by a unit test: a toast would show. Tier 1 proves them.

#![allow(unsafe_code)]

use super::{APP_ID, fallback_args, powershell_exe};
use std::process::{Command, Stdio};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::HSTRING;

/// `RoInitialize(RO_INIT_MULTITHREADED)`, `XmlDocument`, `LoadXml`,
/// `CreateToastNotification`, `CreateToastNotifierWithId` under Windows
/// PowerShell's app id and `Show`, then `RoUninitialize`. Any call's error is
/// the Err, which is the fallback's trigger.
pub fn worker(xml: String) -> Result<(), String> {
    in_apartment(|| {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    })
}

/// Runs `f` on this thread between `RoInitialize(RO_INIT_MULTITHREADED)` and
/// `RoUninitialize`; an init error is the Err, as is any error of `f`.
pub(crate) fn in_apartment<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
    keep_mta_alive();
    // SAFETY: the thread is the toast's own, and RoUninitialize below balances
    // this call when it succeeds.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.message())?;
    let r = f().map_err(|e| e.message());
    // SAFETY: balances the RoInitialize above, on the same thread.
    unsafe { RoUninitialize() };
    r
}

/// Holds the process's MTA open for good. The windows crate caches each
/// activation factory in a process-wide static; when a toast thread's
/// RoUninitialize was the last MTA user, the MTA went down, COM could unload
/// the server DLL, and the next toast called through the dangling cached
/// factory (chatqd 1.5.1, 0xc0000005 in ActivateInstance<XmlDocument>, as a
/// run's "done" toast showed). The cookie is never released, so the MTA, and
/// the factories, outlive every toast thread. The per-thread pair stays: it is
/// harmless beside this and keeps each thread's own init error reported.
fn keep_mta_alive() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: no arguments; the cookie is leaked on purpose. A failure
        // (out of memory) leaves the old behaviour, so it is not reported.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}

/// The script pwsh 7 runs, in Windows PowerShell by its full path, hidden and
/// not waited for. An Err is the spawn's: the report then reads `toast: <err>`.
#[allow(clippy::zombie_processes)] // a toast has nothing to wait for
pub fn fallback(xml: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = powershell_exe(std::env::var("SystemRoot").ok().as_deref());
    Command::new(exe)
        .args(fallback_args(xml))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::CoFreeUnusedLibrariesEx;

    /// A toast thread's apartment setup over and over, with COM told to
    /// unload unused servers between threads: without keep_mta_alive the
    /// cached XmlDocument factory dangles. Shows nothing.
    #[test]
    fn xml_documents_on_fresh_threads_survive_com_unloading() {
        for i in 0..50 {
            std::thread::spawn(move || {
                in_apartment(|| {
                    let doc = XmlDocument::new()?;
                    doc.LoadXml(&HSTRING::from("<toast><visual/></toast>"))
                })
            })
            .join()
            .unwrap_or_else(|_| panic!("thread {i} panicked"))
            .unwrap_or_else(|e| panic!("thread {i}: {e}"));
            // SAFETY: plain flush of unused servers, no pointers.
            unsafe { CoFreeUnusedLibrariesEx(0, None) };
        }
    }
}
