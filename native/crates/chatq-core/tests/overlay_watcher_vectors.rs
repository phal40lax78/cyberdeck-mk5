//! native/vectors/overlay-watcher.json (tests/vectors/overlay-watcher.ps1):
//! Test-ChatqLockHeld's answer on watcher.lock, through [lock_held], each
//! case's lock, attributes and other handle made in a data/ of its own.
//! Windows only: the answers are its share modes and attributes; Unix's
//! flock is fsx's own unit test.

#![cfg(windows)]

mod common;

use chatq_core::fsx::lock_held;
use chatq_core::paths::Paths;
use common::{Report, load};
use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;

/// Another handle on the lock, sharing `share` (0 is .NET's None, 3 its
/// ReadWrite).
fn hold(p: &Path, share: u32) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(share)
        .open(p)
        .unwrap()
}

fn set_readonly(p: &Path, on: bool) {
    let mut perm = fs::metadata(p).unwrap().permissions();
    perm.set_readonly(on);
    fs::set_permissions(p, perm).unwrap();
}

#[test]
fn every_lock_reads_as_powershell_reads_it() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut r = Report::new("overlay-watcher.json");
    for (n, c) in load("overlay-watcher").into_iter().enumerate() {
        let i = &c.input;
        let dir = here
            .join("../../target/test-data/core-watcher")
            .join(format!("v{}", n + 1));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        let p = Paths::new(dir.to_str().unwrap());
        let lock = p.lock();
        match i["lock"].as_str().unwrap() {
            "file" => {
                let attrs = if i["hidden"] == true {
                    FILE_ATTRIBUTE_HIDDEN
                } else {
                    0
                };
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .attributes(attrs)
                    .open(&lock)
                    .unwrap()
                    .write_all(i["text"].as_str().unwrap().as_bytes())
                    .unwrap();
            }
            "directory" => fs::create_dir(&lock).unwrap(),
            "deleted" => {
                fs::write(&lock, "").unwrap();
                fs::remove_file(&lock).unwrap();
            }
            k @ ("symlink" | "symlink-dangling" | "symlink-dir") => {
                let t = lock.with_file_name("watcher.target");
                let made = if k == "symlink-dir" {
                    fs::create_dir(&t).unwrap();
                    std::os::windows::fs::symlink_dir(&t, &lock)
                } else {
                    fs::write(&t, "").unwrap();
                    std::os::windows::fs::symlink_file(&t, &lock)
                };
                if let Err(e) = made {
                    // no Developer Mode nor the privilege: not a pass
                    println!("skipped {}: cannot make a symbolic link: {e}", c.name);
                    continue;
                }
                if k == "symlink-dangling" {
                    fs::remove_file(&t).unwrap();
                }
            }
            _ => {}
        }
        if i["pidFile"] == true {
            fs::write(p.pid(), "4242\r\n").unwrap();
        }
        let holder = match i["holder"].as_str().unwrap() {
            "exclusive" => Some(hold(&lock, 0)),
            "shared" => Some(hold(&lock, 3)),
            "released" => {
                drop(hold(&lock, 0));
                None
            }
            _ => None,
        };
        let readonly = i["readOnly"] == true;
        if readonly {
            set_readonly(&lock, true);
        }
        let got = json!(lock_held(&lock));
        drop(holder);
        if readonly {
            // so the next run can clear the folder
            set_readonly(&lock, false);
        }
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
