// Demo mode's start (App::demo): where its director is, the Python it needs
// and the console it runs in. A checkout runs its own tools/overlay_scene.py;
// an install has no tools/, so the exe carries the script and the example
// scene and puts them in data/demo/, always the ones of its own version.
// With no Python 3.8 or later the user is asked, and on Yes winget installs it.

use std::path::{Path, PathBuf};

/// Beside the data folder, in a checkout. None in an install.
pub(crate) fn checkout_tool(data: &Path) -> Option<PathBuf> {
    let tool = data.parent()?.join("tools").join("overlay_scene.py");
    tool.is_file().then_some(tool)
}

/// The script finds its scenes from its own place (overlay_scene.ROOT), so
/// the two lie under data/demo/ as they do in the repo.
#[cfg(any(windows, test))]
const CARRIED: [(&str, &str); 2] = [
    (
        "tools/overlay_scene.py",
        include_str!("../../../../tools/overlay_scene.py"),
    ),
    (
        "tools/scenes/example.json",
        include_str!("../../../../tools/scenes/example.json"),
    ),
];

/// The director to run: the checkout's, else the exe's own written out.
#[cfg(any(windows, test))]
fn tool(data: &Path) -> std::io::Result<PathBuf> {
    if let Some(t) = checkout_tool(data) {
        return Ok(t);
    }
    let root = data.join("demo");
    for (name, text) in CARRIED {
        let to = root.join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(&root))?;
        std::fs::write(to, text)?;
    }
    Ok(root.join(CARRIED[0].0))
}

#[cfg(windows)]
pub(super) use win::start;

#[cfg(windows)]
mod win {
    use std::os::windows::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::packcli::Ui as _;
    use crate::picker::Picker;
    use crate::selflog;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    const TITLE: &str = "Demo mode";
    const ASK: &str = "Demo mode needs Python 3.8 or later, which was not found on this PC.\n\n\
        Install Python 3.13 now? winget downloads it from python.org, and \
        Windows may ask for permission. Demo mode starts when it is done.";
    const FAILED: &str = "Python was not installed.\n\n\
        Install Python 3.13 from python.org, then press Demo mode again.";

    /// One start at a time: a second press while the question or the install
    /// is up does nothing.
    static BUSY: AtomicBool = AtomicBool::new(false);

    /// On a thread of its own: the question and the install wait.
    pub fn start(data: PathBuf) {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            match run(&data) {
                Ok(said) => selflog::line(&format!("ui: demo mode {said}")),
                Err(e) => selflog::line(&format!("ui: demo mode not started: {e}")),
            }
            BUSY.store(false, Ordering::SeqCst);
        });
    }

    fn run(data: &Path) -> Result<&'static str, String> {
        let tool = super::tool(data).map_err(|e| e.to_string())?;
        let py = match python() {
            Some(py) => py,
            None => {
                let mut ui = Picker::new();
                if !ui.ask(TITLE, ASK) {
                    return Ok("not started: no Python, and none wanted");
                }
                let installed = install();
                match python() {
                    Some(py) => py,
                    None => {
                        ui.tell(TITLE, FAILED, false);
                        return Err(format!("no Python after winget: {installed}"));
                    }
                }
            }
        };
        console(&py, &tool, data).map_err(|e| e.to_string())?;
        Ok("started")
    }

    /// A Python that runs the director (3.8, for Path.unlink's missing_ok).
    /// By full path too: an install made while the overlay runs is not on the
    /// PATH the overlay started with. Python's install manager, with no
    /// runtime yet, would install one unasked at any launch
    /// (docs.python.org/3/using/windows.html): not for this look.
    fn python() -> Option<PathBuf> {
        let mut all = vec![PathBuf::from("py")];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let programs = PathBuf::from(local).join("Programs").join("Python");
            all.push(programs.join("Launcher").join("py.exe"));
            all.push(programs.join("Python313").join("python.exe"));
        }
        all.push(PathBuf::from("python"));
        all.into_iter().find(|p| {
            quiet(p)
                .env("PYTHON_MANAGER_AUTOMATIC_INSTALL", "false")
                .args([
                    "-I",
                    "-c",
                    "import sys; sys.exit(sys.version_info < (3, 8))",
                ])
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    /// winget's own window is hidden; Python's installer shows its progress.
    fn install() -> String {
        let r = quiet(Path::new("winget"))
            .args(["install", "-e", "--id", "Python.Python.3.13"])
            .args(["--source", "winget", "--disable-interactivity"])
            .args(["--accept-source-agreements", "--accept-package-agreements"])
            .status();
        r.map_or_else(|e| e.to_string(), |s| s.to_string())
    }

    fn quiet(exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        c
    }

    fn console(py: &Path, tool: &Path, data: &Path) -> std::io::Result<()> {
        let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let (py, tool, data) = (q(py), q(tool), q(data));
        let line = format!("& {py} -I -X utf8 {tool} --menu --live {data}");
        // Not this process's handles: its stdin is the host's pipe, held
        // by the quit watcher's blocking read, and py.exe stuck behind that
        // read at its start; its stdout is NUL. The director takes its
        // window's own console (overlay_scene.own_console).
        Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", &line])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An install gets the exe's own copy, an older one there replaced; a
    /// checkout runs its own and nothing is written.
    #[test]
    fn an_install_gets_the_carried_director_and_a_checkout_its_own() {
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("demorun-test");
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        std::fs::create_dir_all(data.join("demo/tools")).unwrap();
        std::fs::write(data.join("demo/tools/overlay_scene.py"), "old").unwrap();
        assert_eq!(checkout_tool(&data), None);
        let got = tool(&data).unwrap();
        assert!(got.starts_with(data.join("demo")));
        assert_eq!(std::fs::read_to_string(&got).unwrap(), CARRIED[0].1);
        assert!(data.join("demo/tools/scenes/example.json").is_file());

        std::fs::remove_dir_all(data.join("demo")).unwrap();
        std::fs::create_dir_all(root.join("tools")).unwrap();
        std::fs::write(root.join("tools/overlay_scene.py"), "mine").unwrap();
        assert_eq!(tool(&data).unwrap(), root.join("tools/overlay_scene.py"));
        assert!(!data.join("demo").exists());
    }
}
