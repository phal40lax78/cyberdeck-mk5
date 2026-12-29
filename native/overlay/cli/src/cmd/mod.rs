//! The commands, one module each.

mod cache;
mod changes;
mod chatq;
mod chatqset;
pub mod chats;
mod console;
mod deck;
mod digest;
mod doctor;
mod find;
mod install;
mod menu;
mod notify;
mod print;
mod prompts;
mod qlist;
mod qlog;
mod qrm;
mod qrun;
mod queue;
mod resolve;
mod rows;
pub mod runs;
pub mod tab;
mod uninstall;
mod usage;
mod watch;

use crate::ask::{Key, Keys};
use crate::out;
use crate::req::Request;

pub fn run(r: &Request) -> i32 {
    match r.cmd.as_str() {
        "chatarchive" => chats::archive(r),
        "chatclean" => chats::clean(r),
        "chatrestore" => chats::restore(r),
        "chatrm" => chats::remove(r),
        "forget-chat" => chats::forget(r),
        "chat" => menu::run(r),
        "chatcache" => cache::run(r),
        "chatchanges" => changes::run(r),
        "chatconsole" => console::run(r),
        "chatdigest" => digest::run(r),
        "chatdoctor" => doctor::run(r),
        "chatfind" => find::run_find(r),
        "chatindex" => find::run_index(r),
        "install-finish" => install::run(r),
        "uninstall-prepare" => uninstall::run(r),
        "chatnotify" => notify::run(r),
        "chatprompts" => prompts::run(r),
        "chatproviders" => find::run_providers(r),
        "chatq" => chatq::run(r),
        "chatqlist" => qlist::run(r),
        "chatqlog" => qlog::run(r),
        "chatqrm" => qrm::run(r),
        "chatqrun" => qrun::run(r),
        "chatrun" => runs::run(r),
        "chatruns" => runs::list(r),
        "chatusage" => usage::run(r),
        "cyberdeck" if r.flag("Print") => print::run(r),
        "cyberdeck" => deck::run(r),
        "probe-keys" => probe_keys(r),
        "probe-echo" => probe_echo(r),
        _ => 64,
    }
}

/// Under the test variable alone (req.rs): the request as it arrived, for the
/// round trip of tests/sections/thin.ps1.
fn probe_echo(r: &Request) -> i32 {
    let got = serde_json::json!({
        "args": r.args, "cwd": r.cwd, "root": r.root, "claude": r.claude, "core": r.core,
    });
    out::line(&got.to_string());
    0
}

/// Under the test variable alone (req.rs): a y/N, then every key to Enter,
/// each said. What tests/sections/thin.ps1 types into through a pseudo-console.
fn probe_keys(r: &Request) -> i32 {
    let yes = crate::ask::confirm("probe", r.args.contains_key("Force"));
    out::line(&format!("yes={yes}"));
    let Some(mut keys) = Keys::open() else {
        out::line("no console");
        return 1;
    };
    out::line("ready");
    loop {
        let key = keys.next();
        match key {
            Some(Key::Char(c)) => out::line(&format!("key U+{:04X}", u32::from(c))),
            Some(ref k) => out::line(&format!("key {k:?}")),
            None => return 1,
        }
        // for the pseudo-terminal test: a panic while the terminal is held
        if key == Some(Key::Char('!')) {
            panic!("probe");
        }
        if key == Some(Key::Enter) {
            return 0;
        }
    }
}

/// The shell's pipes are not for a child to inherit: a panel or a run that
/// outlives this process would hold them, and the shell would wait for it.
#[cfg(windows)]
pub fn keep_handles() {
    use windows::Win32::Foundation::{HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
    use windows::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: a standard handle; one that takes no flag stays as it is
        unsafe {
            if let Ok(h) = GetStdHandle(which) {
                let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
    }
}

/// Ctrl+C during a wait ends the chatqd that waits, which has no console of
/// its own to hear it.
#[cfg(windows)]
pub fn end_with_ctrl_c(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle as _;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::Win32::System::Threading::TerminateProcess;
    use windows::core::BOOL;
    static WAITER: AtomicIsize = AtomicIsize::new(0);
    unsafe extern "system" fn handler(_: u32) -> BOOL {
        let h = WAITER.load(Ordering::SeqCst);
        if h != 0 {
            // SAFETY: the handle of this process's own child, open while it waits
            let _ = unsafe { TerminateProcess(HANDLE(h as *mut _), 130) };
        }
        // and then the default: this process ends too
        BOOL(0)
    }
    WAITER.store(child.as_raw_handle() as isize, Ordering::SeqCst);
    // SAFETY: a handler that lives as long as the process
    let _ = unsafe { SetConsoleCtrlHandler(Some(handler), true) };
}

/// A Mac's child stays in the terminal's foreground process group, so
/// Ctrl+C there sends SIGINT to the shell, this process and the child alike:
/// nothing to pass on. While a key is awaited it is a key instead
/// ([Keys](crate::ask::Keys)).
#[cfg(not(windows))]
pub fn end_with_ctrl_c(_: &std::process::Child) {}
