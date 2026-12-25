//! native/vectors/agy-hub.json: [agy_hub] against Get-ChatAgyHub
//! (src/agyhub.ps1) over the files of a home's `daemon` folder and the
//! processes that run. A case's times are Unix seconds; the files are written
//! here with that write time, and the process table is the closure's.

mod common;

use chatq_core::runpre::agy_hub;
use common::{Report, load};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

/// A Unix second as the FILETIME `procs::start_of` reads a process start in.
fn filetime(secs: u64) -> u64 {
    (secs + 11_644_473_600) * 10_000_000
}

fn write_case(dir: &Path, files: &Value) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let Some(files) = files.as_array() else {
        return;
    };
    let daemon = dir.join("daemon");
    std::fs::create_dir_all(&daemon).unwrap();
    for f in files {
        let p = daemon.join(f["name"].as_str().unwrap());
        std::fs::write(&p, f["text"].as_str().unwrap()).unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(f["mtime"].as_u64().unwrap());
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
}

#[test]
fn every_hub_as_powershell_finds_it() {
    let mut r = Report::new("agy-hub.json");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/agy-hub");
    for (n, c) in load("agy-hub").into_iter().enumerate() {
        let dir = root.join(n.to_string());
        write_case(&dir, &c.input["files"]);
        let procs = c.input["procs"].as_object().expect("procs").clone();
        let start_of = |pid: u32| {
            procs
                .get(&pid.to_string())
                .map(|s| filetime(s.as_u64().expect("a start")))
        };
        let got = match agy_hub(&dir.to_string_lossy(), &start_of) {
            Some(h) => json!({"found": true, "port": h.port, "pid": h.pid}),
            None => json!({"found": false, "port": null, "pid": null}),
        };
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
