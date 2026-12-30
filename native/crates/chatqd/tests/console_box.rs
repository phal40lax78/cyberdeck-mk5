//! `chatqd console-box` on a real console: this test's own exe, started again
//! on a hidden console of its own, draws an input box as Copilot CLI does and
//! keeps what is sent from it.
#![cfg(windows)]

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT,
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, ReadConsoleW, SetConsoleMode, WriteConsoleW,
};

const DIR: &str = "CHATQ_TEST_CONSOLE_BOX";
const PROMPT: &str = "Fix the build,\r\nthen run it — 안녕하세요 @READ";

/// The chat in the hidden console: what is in its box when it starts is in
/// `box`, and what is sent goes to `sent`. With `deaf` there it reads its keys
/// and shows none.
#[test]
#[ignore = "started by the tests below"]
fn the_chat() {
    let Some(dir) = std::env::var_os(DIR).map(PathBuf::from) else {
        return;
    };
    let open = |name| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
            .unwrap()
    };
    let (keys, screen): (File, File) = (open("CONIN$"), open("CONOUT$"));
    let (keys, screen) = (HANDLE(keys.as_raw_handle()), HANDLE(screen.as_raw_handle()));
    let out = CONSOLE_MODE(ENABLE_PROCESSED_OUTPUT.0 | ENABLE_VIRTUAL_TERMINAL_PROCESSING.0);
    unsafe {
        SetConsoleMode(keys, ENABLE_VIRTUAL_TERMINAL_INPUT).unwrap();
        SetConsoleMode(screen, out).unwrap();
    }
    let draw = |text: &str| {
        let rule = "─".repeat(60);
        let text = text.replace('\n', "\r\n  ");
        let all = format!("\x1b[2J\x1b[H● done\r\n{rule}\r\n❯ {text}\r\n{rule}\r\n / commands");
        let all: Vec<u16> = all.encode_utf16().collect();
        unsafe { WriteConsoleW(screen, &all, None, None) }.unwrap();
    };
    let deaf = dir.join("deaf").exists();
    let mut text = fs::read_to_string(dir.join("box")).unwrap_or_default();
    draw(&text);
    fs::write(dir.join("up"), "").unwrap();
    let mut typed = String::new();
    loop {
        let (mut units, mut n) = ([0u16; 256], 0);
        unsafe { ReadConsoleW(keys, units.as_mut_ptr().cast(), 256, &raw mut n, None) }.unwrap();
        typed += &String::from_utf16_lossy(&units[..n as usize]);
        if deaf {
            continue;
        }
        if let Some((start, rest)) = typed.split_once("\x1b[200~")
            && let Some((paste, rest)) = rest.split_once("\x1b[201~")
        {
            text = format!("{text}{start}{paste}");
            typed = rest.to_string();
            draw(&text);
        }
        if typed == "\r" {
            fs::write(dir.join("sent.new"), &text).unwrap();
            fs::rename(dir.join("sent.new"), dir.join("sent")).unwrap();
            return;
        }
    }
}

struct Chat {
    dir: PathBuf,
    child: Child,
}

impl Drop for Chat {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(what: &Path) {
    let since = Instant::now();
    while !what.exists() {
        assert!(since.elapsed() < Duration::from_secs(60), "{what:?}");
        sleep(Duration::from_millis(20));
    }
}

impl Chat {
    fn new(name: &str, in_box: &str, deaf: bool) -> Chat {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-console-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("box"), in_box).unwrap();
        if deaf {
            fs::write(dir.join("deaf"), "").unwrap();
        }
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_chat", "--ignored", "--nocapture"])
            .env(DIR, &dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let chat = Chat { dir, child };
        until(&chat.dir.join("up"));
        chat
    }

    /// `console-box`'s exit code, the user away for `idle` seconds.
    fn asked(&self, idle: u32, ty: bool) -> Option<i32> {
        let seams = self.dir.join("seams.json");
        fs::write(&seams, format!(r#"{{"idleSeconds":{idle}}}"#)).unwrap();
        let mut c = Command::new(env!("CARGO_BIN_EXE_chatqd"))
            .args(["console-box", "--pid", &self.child.id().to_string()])
            .args(ty.then_some("--type"))
            .env("CHATQ_NATIVE_SEAMS", &seams)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut to = c.stdin.take().unwrap();
        to.write_all(PROMPT.as_bytes()).unwrap();
        drop(to);
        c.wait().unwrap().code()
    }

    fn sent(&self) -> bool {
        self.dir.join("sent").exists()
    }
}

#[test]
fn a_prompt_is_typed_into_an_empty_box_and_sent() {
    let chat = Chat::new("sent", "", false);
    assert_eq!(chat.asked(1, false), Some(1), "somebody is typing");
    assert_eq!(chat.asked(1, true), Some(1));
    assert_eq!(chat.asked(9, false), Some(0));
    assert!(!chat.sent(), "a look types nothing");
    assert_eq!(chat.asked(9, true), Some(0));
    until(&chat.dir.join("sent"));
    let sent = fs::read_to_string(chat.dir.join("sent")).unwrap();
    assert_eq!(sent.trim_end(), PROMPT.replace("\r\n", "\n"));
}

#[test]
fn a_box_in_use_is_left_alone() {
    let chat = Chat::new("in-use", "the user's own", false);
    assert_eq!(chat.asked(9, false), Some(1));
    assert_eq!(chat.asked(9, true), Some(1));
    assert!(!chat.sent());
}

#[test]
fn a_paste_the_box_does_not_show_is_not_sent() {
    let chat = Chat::new("deaf", "", true);
    assert_eq!(chat.asked(9, true), Some(2));
}

#[test]
fn a_program_with_no_console_or_gone_is_not_typed_into() {
    let chat = Chat::new("gone", "", false);
    let pid = chat.child.id().to_string();
    drop(chat);
    let code = |pid: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_chatqd"))
            .args(["console-box", "--pid", pid, "--type"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        out.status.code()
    };
    assert_eq!(code(&pid), Some(1));
    assert_eq!(code("x"), Some(64));
}
