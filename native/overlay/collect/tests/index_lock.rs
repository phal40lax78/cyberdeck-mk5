//! data/index.lock between the two languages: PowerShell's writers of the
//! chat index ([Open-ChatIndexLock](src/core.ps1)) and Rust's
//! ([drop_index_row](native/overlay/collect/src/remove/store.rs), which
//! takes it as [index::sync_in] does) each wait for the other, and read the
//! index only once the lock is had: a row the holder adds is still there
//! after. Windows PowerShell loads a copy of the tool in a folder of the
//! test's own, so its data/ is that copy's.

#![cfg(windows)]

use chatq_core::fsx;
use chatq_overlay_collect::remove::store::drop_index_row;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const GONE: &str = r"X:\chats\gone.jsonl";
const KEPT: &str = r"X:\chats\kept.jsonl";
const ADDED: &str = r"X:\chats\added.jsonl";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("the repo")
        .to_path_buf()
}

/// A folder with the tool in tool/ and two rows in tool/data/chat-index.csv.
fn sandbox(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("index-lock")
        .join(name);
    let _ = fs::remove_dir_all(&d);
    let tool = d.join("tool");
    fs::create_dir_all(tool.join("src")).expect("src");
    fs::create_dir_all(tool.join("data")).expect("data");
    let root = repo();
    fs::copy(
        root.join("Chat-Session-Agent-Mk5.ps1"),
        tool.join("Chat-Session-Agent-Mk5.ps1"),
    )
    .expect("the loader");
    for e in fs::read_dir(root.join("src")).expect("src") {
        let e = e.expect("a part");
        if e.path().is_file() {
            fs::copy(e.path(), tool.join("src").join(e.file_name())).expect("a part");
        }
    }
    fs::write(
        index(&d),
        format!(
            "\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\"\r\n{}{}",
            row(GONE),
            row(KEPT)
        ),
    )
    .expect("the index");
    d
}

fn index(d: &Path) -> PathBuf {
    d.join("tool").join("data").join("chat-index.csv")
}

fn row(p: &str) -> String {
    format!("\"claude\",\"{p}\",\"1\",\"1\",\"i\",\"t\",\"ai\",\"g\",\"False\"\r\n")
}

fn has(d: &Path, path: &str) -> bool {
    fs::read_to_string(index(d))
        .expect("the index")
        .contains(path)
}

/// The lock holder's own save, made while the other side waits: a writer
/// that had read ahead of the lock would write the index back without it.
fn add_row(d: &Path) {
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(index(d))
        .expect("the index");
    f.write_all(row(ADDED).as_bytes()).expect("a row");
}

/// Windows PowerShell with the copy loaded, then `script`; `$d` is the
/// test's folder. Nothing of this machine's chats is in reach.
fn powershell(d: &Path, script: &str) -> Child {
    let q = d.to_string_lossy().replace('\'', "''");
    let text = format!(
        "$ErrorActionPreference = 'Stop'\r\n$d = '{q}'\r\n. (Join-Path $d 'tool\\Chat-Session-Agent-Mk5.ps1')\r\n{script}\r\n"
    );
    let file = d.join("run.ps1");
    // the mark: 5.1 reads a script without one in the ANSI code page
    fs::write(&file, format!("\u{FEFF}{text}")).expect("the script");
    let home = d.join("home");
    let mut c = Command::new("powershell.exe");
    c.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(&file)
    .stdin(Stdio::null());
    for k in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "COPILOT_HOME",
        "GEMINI_CLI_HOME",
        "CHAT_CODE_USER",
    ] {
        c.env(k, &home);
    }
    c.env("CHATQ_WATCHER", "1")
        .env("CHATQ_OVERLAY", "1")
        .env("CHATQ_NOFRONT", "1")
        .env_remove("CHATQ_ROLE")
        .spawn()
        .expect("powershell")
}

/// Until `p` is there; the child ended first is a failure.
fn wait_for(p: &Path, child: &mut Child) {
    let t = Instant::now();
    while !p.exists() {
        if let Some(s) = child.try_wait().expect("the child") {
            assert!(p.exists(), "PowerShell ended ({s}) without {}", p.display());
        }
        assert!(t.elapsed() < Duration::from_secs(60), "no {}", p.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn lock_rust_waits_while_powershell_holds_it() {
    let d = sandbox("ps-holds");
    let mut ps = powershell(
        &d,
        r"$lk = Open-ChatIndexLock
if (-not $lk) { exit 2 }
Set-Content -LiteralPath (Join-Path $d 'held') 'x'
for ($i = 0; $i -lt 500 -and -not (Test-Path -LiteralPath (Join-Path $d 'release')); $i++) { Start-Sleep -Milliseconds 20 }
$lk.Dispose()",
    );
    wait_for(&d.join("held"), &mut ps);
    let at = index(&d);
    let rust = std::thread::spawn(move || drop_index_row(&at, Path::new(GONE)));
    std::thread::sleep(Duration::from_secs(1));
    let early = !has(&d, GONE) || rust.is_finished();
    add_row(&d);
    fs::write(d.join("release"), "x").expect("release");
    rust.join().expect("the removal");
    assert!(ps.wait().expect("powershell").success());
    assert!(!early, "Rust wrote while PowerShell held the lock");
    assert!(!has(&d, GONE));
    assert!(has(&d, ADDED), "Rust read before it had the lock");
}

#[test]
fn lock_powershell_waits_while_rust_holds_it() {
    let d = sandbox("rust-holds");
    let held = fsx::try_lock(&index(&d).with_file_name("index.lock")).expect("the lock");
    let mut ps = powershell(
        &d,
        &format!(
            "Set-Content -LiteralPath (Join-Path $d 'ready') 'x'\r\nRemove-ChatIndexRow '{GONE}'"
        ),
    );
    wait_for(&d.join("ready"), &mut ps);
    std::thread::sleep(Duration::from_secs(1));
    let early = !has(&d, GONE) || ps.try_wait().expect("the child").is_some();
    add_row(&d);
    drop(held);
    assert!(ps.wait().expect("powershell").success());
    assert!(!early, "PowerShell wrote while Rust held the lock");
    assert!(!has(&d, GONE));
    assert!(has(&d, ADDED), "PowerShell read before it had the lock");
}
