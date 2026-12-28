// The Start menu's "Cyberdeck Mk.5": the way back to a closed overlay with
// no terminal and no VS Code. The host makes it as it starts, once a tool
// folder: data/native/start-menu.json keeps the exe it was made for, so one
// the user deleted stays deleted, and a moved folder gets it anew. It runs
// the stable copy in bin/current/, a path no release changes, with `--start`
// (launchcli.rs). It has to lie in %APPDATA%, where Windows looks for it;
// it is a pointer and holds no data. chatuninstall takes it away
// ([Remove-ChatStartMenu](src/discoverability.ps1)).

use std::path::{Path, PathBuf};

use chatq_core::fsx;
use chatq_core::launch::TARGET;
use chatq_core::time::Flavour;
use chatq_overlay_collect::host::HostLog;
use chatq_overlay_collect::host::launch::LEAF;
use chatq_overlay_collect::paths::OverlayPaths;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR};

const NAME: &str = "Cyberdeck Mk.5.lnk";

/// The shortcut made for the tool folder `data` is in, on a thread of its
/// own: the host's start does not wait for COM. Never under CHATQ_NOTRAY,
/// which every test's host runs with: it would land in the real Start menu.
pub fn ensure(data: &str) {
    if std::env::var_os("CHATQ_NOTRAY").is_some() {
        return;
    }
    let Some(roaming) = std::env::var_os("APPDATA") else {
        return;
    };
    let menu = PathBuf::from(roaming).join(r"Microsoft\Windows\Start Menu\Programs");
    let data = data.to_string();
    std::thread::spawn(move || {
        if let Err(e) = ensure_in(&data, &menu) {
            HostLog::new(OverlayPaths::from_data(&data).overlay_log())
                .line(&format!("the Start menu's shortcut was not made: {e}"));
        }
    });
}

/// [ensure] with the menu's folder named; whether one was made.
fn ensure_in(data: &str, menu: &Path) -> Result<bool, String> {
    let paths = OverlayPaths::from_data(data);
    let exe = Path::new(&paths.core.root)
        .join("bin")
        .join("current")
        .join(TARGET)
        .join(LEAF);
    if !exe.is_file() {
        return Ok(false);
    }
    let marker = paths.core.native_file("start-menu.json");
    let want = serde_json::json!({ "exe": exe.to_string_lossy() });
    if fsx::read_json(&marker, Flavour::Desktop).is_some_and(|m| m["exe"] == want["exe"]) {
        return Ok(false);
    }
    std::fs::create_dir_all(menu).map_err(|e| e.to_string())?;
    write(&menu.join(NAME), &exe, data).map_err(|e| e.message())?;
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fsx::save_text(&marker, &want.to_string()).map_err(|e| e.to_string())?;
    Ok(true)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn write(link: &Path, exe: &Path, data: &str) -> windows::core::Result<()> {
    let exe = wide(&exe.to_string_lossy());
    let args = wide(&format!("--start \"{}\"", data.trim_end_matches('\\')));
    let about = wide("Open the Cyberdeck Mk.5 overlay");
    let link = wide(&link.to_string_lossy());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(exe.as_ptr()))?;
        l.SetArguments(PCWSTR(args.as_ptr()))?;
        l.SetDescription(PCWSTR(about.as_ptr()))?;
        l.cast::<IPersistFile>()?.Save(PCWSTR(link.as_ptr()), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::STGM_READ;

    fn arguments(link: &Path) -> String {
        let link = wide(&link.to_string_lossy());
        let mut buf = [0u16; 1024];
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.cast::<IPersistFile>()
                .unwrap()
                .Load(PCWSTR(link.as_ptr()), STGM_READ)
                .unwrap();
            l.GetArguments(&mut buf).unwrap();
        }
        let end = buf.iter().position(|&c| c == 0).unwrap();
        String::from_utf16_lossy(&buf[..end])
    }

    #[test]
    fn it_is_made_once_a_folder_and_stays_deleted() {
        let base = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join(format!("startmenu.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, menu) = (base.join("my tool"), base.join("menu"));
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let data = data.to_string_lossy().into_owned();
        let link = menu.join(NAME);
        // no stable copy to point at: none made, and none remembered
        assert_eq!(ensure_in(&data, &menu), Ok(false));
        assert!(!link.exists());
        let bin = root.join("bin").join("current").join(TARGET);
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(LEAF), "exe").unwrap();
        assert_eq!(ensure_in(&data, &menu), Ok(true));
        assert_eq!(arguments(&link), format!("--start \"{data}\""));
        std::fs::remove_file(&link).unwrap();
        assert_eq!(ensure_in(&data, &menu), Ok(false));
        assert!(!link.exists());
        // the folder moved, its data with it
        let moved = base.join("moved");
        std::fs::rename(&root, &moved).unwrap();
        let data = moved.join("data").to_string_lossy().into_owned();
        assert_eq!(ensure_in(&data, &menu), Ok(true));
        assert_eq!(arguments(&link), format!("--start \"{data}\""));
        let _ = std::fs::remove_dir_all(&base);
    }
}
