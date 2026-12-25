// selflog.rs's Win32: the sample's figures, the handle and thread counts the
// spikes ask for, and at exit the loaded modules and mapped fonts. Its Mac
// twin is mac/selflog.rs.
// Private bytes is PROCESS_MEMORY_COUNTERS_EX.PrivateUsage, the figure .NET
// reports as PrivateMemorySize64 (the 271 MB of the WPF overlay).

use std::collections::BTreeMap;
use std::sync::atomic::Ordering::SeqCst;

use windows::Win32::Foundation::{CloseHandle, HMODULE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery,
};
use windows::Win32::System::ProcessStatus::{
    EnumProcessModules, GetMappedFileNameW, GetModuleBaseNameW, GetProcessMemoryInfo,
    PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetCurrentProcessId, GetGuiResources,
};

use super::{MAX_PRIVATE, MB, line};
use crate::win32;

/// What the peak line calls the memory the samples keep.
pub const MEMORY: &str = "private";
/// Modules that would mean a GPU path got loaded after all.
const GPU_MODULES: [&str; 6] = [
    "opengl32.dll",
    "d3d9.dll",
    "d3d11.dll",
    "d3d12.dll",
    "dxgi.dll",
    "vulkan-1.dll",
];

/// Private MB, GDI objects and USER objects now: the tray mode's handle
/// series (tray.rs).
pub fn counts() -> (f64, u32, u32) {
    let process = unsafe { GetCurrentProcess() };
    let mut mem = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    unsafe {
        GetProcessMemoryInfo(
            process,
            &mut mem as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            mem.cb,
        )
        .unwrap()
    };
    let gui = |kind| unsafe { GetGuiResources(process, kind) };
    (
        mem.PrivateUsage as f64 / MB,
        gui(GR_GDIOBJECTS),
        gui(GR_USEROBJECTS),
    )
}

pub fn sample() -> String {
    let process = unsafe { GetCurrentProcess() };
    let mut mem = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    unsafe {
        GetProcessMemoryInfo(
            process,
            &mut mem as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            mem.cb,
        )
        .unwrap()
    };
    MAX_PRIVATE.fetch_max(mem.PrivateUsage, SeqCst);
    let exstyle = win32::our_hwnd().map_or("none".to_string(), |h| {
        format!("{:#010x}", win32::exstyle(h))
    });
    format!(
        "sample private={:.1}MB sections={:.1}MB ws={:.1}MB gdi={} user={} threads={} foreground_ours={} exstyle={exstyle} style_fixes={}",
        mem.PrivateUsage as f64 / MB,
        sections() as f64 / MB,
        mem.WorkingSetSize as f64 / MB,
        unsafe { GetGuiResources(process, GR_GDIOBJECTS) },
        unsafe { GetGuiResources(process, GR_USEROBJECTS) },
        thread_count(),
        win32::is_ours(win32::foreground()),
        win32::style_fixes()
    )
}

/// Committed memory in mapped sections that no file backs, as softbuffer's
/// DIB sections (one per window) are: outside private bytes, so logged
/// beside them.
fn sections() -> usize {
    let process = unsafe { GetCurrentProcess() };
    let (mut total, mut address) = (0usize, 0usize);
    loop {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        if unsafe {
            VirtualQuery(
                Some(address as *const _),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            break;
        }
        if info.Type == MEM_MAPPED && info.State == MEM_COMMIT {
            let mut buf = [0u16; 8];
            if unsafe { GetMappedFileNameW(process, info.BaseAddress, &mut buf) } == 0 {
                total += info.RegionSize;
            }
        }
        address = info.BaseAddress as usize + info.RegionSize;
    }
    total
}

pub(crate) fn thread_count() -> usize {
    let pid = unsafe { GetCurrentProcessId() };
    let mut count = 0;
    unsafe {
        // 0 on a failed snapshot: the gate's sampler thread calls this for
        // an hour, and must not die of a transient failure
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
            return 0;
        };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snapshot, &mut entry).is_ok();
        while more {
            count += (entry.th32OwnerProcessID == pid) as usize;
            more = Thread32Next(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    count
}

/// The module list with any GPU module flagged, and the font files mapped
/// into the process: which fonts were resolved, and that they are mapped
/// (file-backed, outside private bytes), not read in.
/// On this PC MarkAny's injected IMGSF50Filter_x64.dll loads opengl32 and
/// glu32 into every GUI process, so opengl32 alone does not mean Slint did.
pub fn loaded() {
    let process = unsafe { GetCurrentProcess() };
    let mut modules = [HMODULE::default(); 1024];
    let mut needed = 0;
    unsafe {
        EnumProcessModules(
            process,
            modules.as_mut_ptr(),
            size_of_val(&modules) as u32,
            &mut needed,
        )
        .unwrap()
    };
    let count = (needed as usize / size_of::<HMODULE>()).min(modules.len());
    let mut names: Vec<String> = modules[..count]
        .iter()
        .map(|&m| {
            let mut buf = [0u16; 260];
            let len = unsafe { GetModuleBaseNameW(process, Some(m), &mut buf) } as usize;
            String::from_utf16_lossy(&buf[..len]).to_lowercase()
        })
        .collect();
    names.sort();
    let gpu: Vec<&str> = GPU_MODULES
        .into_iter()
        .filter(|g| names.iter().any(|n| n == g))
        .collect();
    let markany = names.iter().any(|n| n == "imgsf50filter_x64.dll");
    line(&format!(
        "modules: {count}; gpu modules loaded: {gpu:?}; markany filter loaded: {markany}"
    ));
    line(&format!("module list: {}", names.join(" ")));

    let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
    let mut address = 0usize;
    loop {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        if unsafe {
            VirtualQuery(
                Some(address as *const _),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            break;
        }
        if info.Type == MEM_MAPPED && info.State == MEM_COMMIT {
            let mut buf = [0u16; 512];
            let len = unsafe { GetMappedFileNameW(process, info.BaseAddress, &mut buf) } as usize;
            let name = String::from_utf16_lossy(&buf[..len]).to_lowercase();
            if [".ttf", ".ttc", ".otf"].iter().any(|e| name.ends_with(e))
                || name.contains("fontcache")
            {
                *fonts
                    .entry(name.rsplit('\\').next().unwrap().to_string())
                    .or_default() += info.RegionSize;
            }
        }
        address = info.BaseAddress as usize + info.RegionSize;
    }
    let fonts: Vec<String> = fonts
        .iter()
        .map(|(n, b)| format!("{n}={:.1}MB", *b as f64 / MB))
        .collect();
    line(&format!("mapped font files: {}", fonts.join(" ")));
}
