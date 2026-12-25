// What the Settings window's shell takes from the kit (docs/settings-window-spec.md
// 5.1): the backend a window process chooses first, the thread-local that
// holds its shell, and the lock a window claims.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use slint::winit_030::winit;

/// How the backend makes the window.
pub struct Opts {
    /// the window asks for the front when it is shown (false under
    /// CHATQ_NOFRONT)
    pub active: bool,
    /// the window's icon is the default skin's still, as the tray's is
    pub icon: bool,
    /// no drop handler (a dragged file gets the no-drop cursor) and no
    /// maximize button
    pub fixed: bool,
}

/// The process's backend: winit with the software renderer, the taskbar entry
/// kept, then `han_fallbacks` (after the backend is chosen: its fonts make
/// Slint's own one first). An Err is a machine that could not make a window.
pub fn backend(opts: Opts) -> Result<(), slint::PlatformError> {
    let icon = opts
        .icon
        .then(|| crate::trayicon::still_of(&crate::skin::Skin::default()))
        .flatten()
        .and_then(|a| winit::window::Icon::from_rgba(a.rgba, a.w as u32, a.h as u32).ok());
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(move |attrs| {
            use winit::platform::windows::WindowAttributesExtWindows;
            use winit::window::WindowButtons;
            let attrs = attrs
                .with_active(opts.active)
                .with_skip_taskbar(false)
                .with_window_icon(icon.clone());
            if opts.fixed {
                attrs
                    .with_drag_and_drop(false)
                    .with_enabled_buttons(WindowButtons::MINIMIZE | WindowButtons::CLOSE)
            } else {
                attrs
            }
        })
        .select()?;
    crate::han_fallbacks();
    Ok(())
}

/// Declares `SHELL`, the thread-local that holds the window's one shell, and
/// `with_shell`, which runs a closure on it: a callback or an answer that
/// comes after the end finds none. The borrow is let go first, so the closure
/// may call back in. The window is on one thread, so its parts are `Rc`s here,
/// as the console's are. A macro because a `thread_local!` cannot be generic
/// over the shell's type.
macro_rules! with_shell {
    ($shell:ty) => {
        thread_local! {
            static SHELL: ::std::cell::RefCell<Option<::std::rc::Rc<$shell>>> =
                const { ::std::cell::RefCell::new(None) };
        }

        fn with_shell(f: impl FnOnce(&::std::rc::Rc<$shell>)) {
            if let Some(s) = SHELL.with(|c| c.borrow().clone()) {
                f(&s);
            }
        }
    };
}
pub(crate) use with_shell;

/// The lock file at `path` (its folder made first), tried `tries` times,
/// `every` apart: the file, held for as long as it is kept, or None where
/// another process holds it. A window that is closing still holds its lock
/// for a moment, so a caller that must not read that as another window tries
/// again.
pub fn claim_lock(path: &Path, tries: u32, every: Duration) -> Option<File> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    for n in 0..tries {
        if let Ok(f) = chatq_core::fsx::try_lock(path) {
            return Some(f);
        }
        if n + 1 < tries {
            std::thread::sleep(every);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("kit-test")
            .join(format!("p{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_lock_is_held_to_its_drop_and_a_second_claim_finds_it_taken() {
        let path = scratch("lock").join("deeper").join("x.lock");
        let first =
            claim_lock(&path, 1, Duration::ZERO).expect("the folder is made and the lock taken");
        assert!(claim_lock(&path, 1, Duration::ZERO).is_none());
        drop(first);
        assert!(claim_lock(&path, 1, Duration::ZERO).is_some());
    }

    #[test]
    fn a_claim_that_retries_waits_for_a_lock_that_is_let_go() {
        let path = scratch("retry").join("x.lock");
        let first = claim_lock(&path, 1, Duration::ZERO).unwrap();
        let letter = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            drop(first);
        });
        let got = claim_lock(&path, 20, Duration::from_millis(50));
        letter.join().unwrap();
        assert!(got.is_some());
    }
}
