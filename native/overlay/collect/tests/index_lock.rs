//! data/index.lock, which each writer of the chat index takes
//! ([drop_index_row](native/overlay/collect/src/remove/store.rs) as
//! [index::sync_in] does) and reads the index only once it is had: a row the
//! holder adds is still there after.

#![cfg(windows)]

use chatq_core::fsx;
use chatq_overlay_collect::remove::store::drop_index_row;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const GONE: &str = r"X:\chats\gone.jsonl";
const KEPT: &str = r"X:\chats\kept.jsonl";
const ADDED: &str = r"X:\chats\added.jsonl";

/// A folder with the tool in tool/ and two rows in tool/data/chat-index.csv.
fn sandbox(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("index-lock")
        .join(name);
    let _ = fs::remove_dir_all(&d);
    let tool = d.join("tool");
    fs::create_dir_all(tool.join("data")).expect("data");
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

#[test]
fn a_removal_reads_the_index_only_once_it_has_the_lock() {
    let d = sandbox("holder-writes");
    let held = fsx::try_lock(&index(&d).with_file_name("index.lock")).expect("the lock");
    let at = index(&d);
    let removal = std::thread::spawn(move || drop_index_row(&at, Path::new(GONE)));
    std::thread::sleep(Duration::from_secs(1));
    let early = !has(&d, GONE) || removal.is_finished();
    add_row(&d);
    drop(held);
    removal.join().expect("the removal");
    assert!(!early, "it wrote while the lock was held");
    assert!(!has(&d, GONE));
    assert!(has(&d, ADDED), "it read before it had the lock");
}

/// A lock held for good delays a removal about 3 s and does not stop it;
/// the removal leaves the lock free after.
#[test]
fn a_removal_waits_for_the_lock_then_goes_all_the_same_and_frees_it() {
    let d = sandbox("held-over");
    let lock = index(&d).with_file_name("index.lock");
    let held = fsx::try_lock(&lock).expect("the lock");
    let t = Instant::now();
    drop_index_row(&index(&d), Path::new(GONE));
    assert!(
        t.elapsed() >= Duration::from_millis(2900),
        "{:?}",
        t.elapsed()
    );
    assert!(!has(&d, GONE) && has(&d, KEPT));
    drop(held);
    drop_index_row(&index(&d), Path::new(KEPT));
    assert!(!has(&d, KEPT));
    drop(fsx::try_lock(&lock).expect("the lock is left free"));
}
