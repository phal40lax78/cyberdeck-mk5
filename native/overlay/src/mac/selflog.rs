// The Mac twin of selflog/win.rs. A sample gives the resident size (not
// Windows' private bytes), the thread count and whether the front window is
// ours; there are no GDI or USER handles (counted 0), and at exit no module
// or font list.

use std::sync::atomic::Ordering::SeqCst;

use super::{MAX_PRIVATE, MB};
use crate::win32;

/// What the peak line calls the memory the samples keep.
pub const MEMORY: &str = "resident";

/// The kernel's figures for this process: None when it will not say.
fn task_info() -> Option<libc::proc_taskinfo> {
    // SAFETY: every field is an integer, so all zeroes is a value of it.
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: info is ours and `size` bytes long; the call writes no more.
    let got = unsafe {
        libc::proc_pidinfo(
            std::process::id() as libc::c_int,
            libc::PROC_PIDTASKINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    (got == size).then_some(info)
}

/// Resident MB and, where Windows has GDI and USER objects, two zeroes.
pub fn counts() -> (f64, u32, u32) {
    let resident = task_info().map_or(0, |i| i.pti_resident_size);
    (resident as f64 / MB, 0, 0)
}

pub fn sample() -> String {
    let (resident, threads) =
        task_info().map_or((0, 0), |i| (i.pti_resident_size, i.pti_threadnum));
    MAX_PRIVATE.fetch_max(resident as usize, SeqCst);
    format!(
        "sample resident={:.1}MB threads={threads} foreground_ours={}",
        resident as f64 / MB,
        win32::is_ours(win32::foreground())
    )
}
