//! native/vectors/launch.json, the engine decision's cases, run through
//! [decide]. tests/sections/native.ps1 runs the same cases through
//! Get-ChatqWatcherEngine, so the two launchers decide from one table.

use chatq_core::fsx::try_lock;
use chatq_core::launch::{
    Ask, Identity, Probes, ack_pending_id, add_pending_pid, binary_path, decide, hooks_native,
    missed, stable_path, verified,
};
use chatq_core::paths::Paths;
use chatq_core::time::stamp_utc;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::path::Path;

fn put(f: &Path, v: &Value) {
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(f, v.to_string()).unwrap();
}

fn pids(g: &Value, k: &str) -> Vec<u32> {
    g[k].as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as u32)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn every_case_decides_as_the_table_says() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let v: Value =
        serde_json::from_str(&fs::read_to_string(here.join("../../vectors/launch.json")).unwrap())
            .unwrap();
    let version = v["version"].as_str().unwrap();
    let cases = v["cases"].as_array().unwrap();
    let hooks = v["hooks"].as_array().unwrap();
    assert!(cases.len() >= 65, "{} cases", cases.len());
    assert!(hooks.len() >= 20, "{} hooks cases", hooks.len());
    let mut bad = Vec::new();
    for (n, c) in cases.iter().chain(hooks).enumerate() {
        let is_hooks = n >= cases.len();
        let (g, e) = (&c["given"], &c["expect"]);
        let dir = here
            .join("../../target/test-data/core-vectors")
            .join(format!("v{}", n + 1));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        let p = Paths::new(dir.to_str().unwrap());
        let now = Utc::now();
        let ago = |secs: f64| stamp_utc(now - Duration::milliseconds((secs * 1000.0) as i64));

        if !g["config"].is_null() {
            put(&p.config(), &g["config"]);
        }
        let named = g["binary"].as_bool() == Some(true);
        let bin = if named {
            let b = dir.join("chatqd-under-test.exe");
            fs::write(&b, "not a real binary").unwrap();
            b
        } else {
            binary_path(&p, version, None)
        };
        if g["versioned"].as_bool() == Some(true) {
            fs::create_dir_all(bin.parent().unwrap()).unwrap();
            fs::write(&bin, "not a real binary").unwrap();
        }
        let stable = stable_path(&p);
        if g["stable"].is_string() {
            fs::create_dir_all(stable.parent().unwrap()).unwrap();
            fs::write(&stable, "not a real binary, stable").unwrap();
        }
        let mut passed = Vec::new();
        for (k, b) in [(&g["verified"], &bin), (&g["stableVerified"], &stable)] {
            let Some(k) = k.as_str() else { continue };
            let id = Identity::of(b).unwrap();
            let size = if k == "stale" { id.size + 1 } else { id.size };
            let mut x = json!({"path": id.path, "size": size, "mtime": id.mtime, "at": ago(60.0)});
            match k {
                "noVersion" => {}
                "otherVersion" => x["version"] = json!("0.9.0"),
                _ => x["version"] = json!(version),
            }
            passed.push(x);
        }
        if !passed.is_empty() {
            put(&p.verified(), &json!({ "passed": passed }));
        }
        if let Some(k) = g["stableMissed"].as_str() {
            let id = Identity::of(&stable).unwrap();
            let size = if k == "stale" { id.size + 1 } else { id.size };
            let v = if k == "otherVersion" {
                "0.9.0"
            } else {
                version
            };
            put(
                &p.missed(),
                &json!({"path": id.path, "size": size, "mtime": id.mtime, "version": v, "at": ago(60.0)}),
            );
        }
        if g["pending"].is_object() {
            // id and pid only where the case has them: an older launcher's
            // record has no id, and a launcher between its two writes no pid
            let mut pj = json!({"version": g["pending"]["version"]});
            for k in ["id", "pid"] {
                if !g["pending"][k].is_null() {
                    pj[k] = g["pending"][k].clone();
                }
            }
            if let Some(a) = g["pending"]["ageSeconds"].as_f64() {
                pj["at"] = json!(ago(a));
            }
            put(&p.pending(), &pj);
        }
        for s in g["steps"].as_array().cloned().unwrap_or_default() {
            let (id, pid) = if s["ack"].is_object() {
                (&s["ack"]["id"], &s["ack"]["pid"])
            } else {
                (&s["addPid"]["id"], &s["addPid"]["pid"])
            };
            let (id, pid) = (id.as_str().unwrap(), pid.as_u64().unwrap() as u32);
            if s["ack"].is_object() {
                ack_pending_id(&p, id, pid);
            } else {
                add_pending_pid(&p, id, pid).unwrap();
            }
        }
        if g["last"].is_object() {
            let mut l = g["last"].clone();
            l["at"] = json!(ago(60.0));
            put(&p.last(), &l);
        }
        if g["pidFile"].as_bool() == Some(true) {
            fs::write(p.pid(), format!("{}\r\n", g["last"]["pid"])).unwrap();
        }
        let mut before = 0;
        if g["fuse"].is_object() {
            let st: Vec<Value> = g["fuse"]["strikes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    json!({"at": ago(s["hoursAgo"].as_f64().unwrap() * 3600.0), "why": s["why"], "pid": s["pid"]})
                })
                .collect();
            if g["fuse"]["version"] == version {
                before = st.len();
            }
            put(
                &p.fuse(),
                &json!({"version": g["fuse"]["version"], "strikes": st, "alerted": g["fuse"]["alerted"]}),
            );
        }

        let (live, alive) = (pids(g, "live"), pids(g, "alive"));
        let is_live = |n: u32| live.contains(&n);
        let is_alive = |n: u32| live.contains(&n) || alive.contains(&n);
        let probes = Probes {
            live_chatqd: &is_live,
            alive: &is_alive,
        };
        let (ran, asked) = (Cell::new(false), Cell::new(false));
        let fail = g["preflight"] == "fail";
        let other = g["stable"] == "other";
        let mut pre = |b: &Path| {
            let (seen, no) = if b == stable {
                (&asked, other)
            } else {
                (&ran, fail)
            };
            seen.set(true);
            if no {
                Err("exit 2".to_string())
            } else {
                Ok(())
            }
        };
        let cfg = g["config"].clone();
        let lock = (g["lockHeld"].as_bool() == Some(true)).then(|| try_lock(&p.lock()).unwrap());
        let fuse_before = fs::read(p.fuse()).ok();
        let ask = Ask {
            engine_env: g["engine"].as_str(),
            cfg: &cfg,
            native_os: true,
            bin: &bin,
            stable: (!named).then_some(stable.as_path()),
            runnable: &|b: &Path| b.is_file(),
            preflight: &mut pre,
            strike: true,
        };
        let native = if is_hooks {
            hooks_native(&p, version, now, g["hooksEnv"].as_str(), &cfg, ask)
        } else {
            decide(&p, version, now, &probes, ask).native
        };
        drop(lock);

        let fuse: Value = fs::read_to_string(p.fuse())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let whys: Vec<String> = if fuse["version"] == version {
            fuse["strikes"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|s| s["why"].as_str().unwrap_or("").to_string())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let new: Vec<String> = whys.iter().skip(before).cloned().collect();
        let want: Vec<String> = e["strikes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect();
        // verified.json holds the file's identity for this version, in one
        // entry for its path
        let ver = |b: &Path| {
            Identity::of(b).is_some_and(|id| {
                let one = fs::read_to_string(p.verified())
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .and_then(|v| v["passed"].as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter(|x| {
                        x["path"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&id.path))
                    })
                    .count()
                    == 1;
                verified(&p, &id, version) && one
            })
        };
        let engine = if native.is_ok() { "native" } else { "ps" };
        let mut diff = Vec::new();
        if engine != e["engine"] {
            diff.push(format!("engine={engine} ({native:?})"));
        }
        if e["fuseUntouched"] == true && fs::read(p.fuse()).ok() != fuse_before {
            diff.push("fuse.json changed".to_string());
        }
        if let Ok(path) = &native {
            let want = e["exe"]
                .as_str()
                .unwrap_or(if named { "env" } else { "versioned" });
            let at = if want == "stable" { &stable } else { &bin };
            let full = Identity::of(at).map(|i| i.path);
            if full.as_deref() != Some(path.as_str()) {
                diff.push(format!("exe={path} not {want}"));
            }
        }
        if asked.get() != e["asked"].as_bool().unwrap_or(false) {
            diff.push(format!("asked={}", asked.get()));
        }
        if g["stable"].is_string() && ver(&stable) != e["stableVerified"].as_bool().unwrap_or(false)
        {
            diff.push(format!("stableVerified={}", ver(&stable)));
        }
        let miss = Identity::of(&stable).is_some_and(|id| missed(&p, &id, version));
        if g["stable"].is_string() && miss != e["stableMissed"].as_bool().unwrap_or(false) {
            diff.push(format!("stableMissed={miss}"));
        }
        if new != want {
            diff.push(format!("strikes={new:?}"));
        }
        if ran.get() != e["preflight"].as_bool().unwrap() {
            diff.push(format!("preflight={}", ran.get()));
        }
        if p.pending().exists() != e["pending"].as_bool().unwrap() {
            diff.push(format!("pending={}", p.pending().exists()));
        }
        if p.pending().exists() && e.get("pid").is_some() {
            let left: Value = fs::read_to_string(p.pending())
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(Value::Null);
            if left["pid"] != e["pid"] {
                diff.push(format!("pid={}", left["pid"]));
            }
        }
        if ver(&bin) != e["verified"].as_bool().unwrap() {
            diff.push(format!("verified={}", ver(&bin)));
        }
        if !diff.is_empty() {
            bad.push(format!(
                "'{}': {}",
                c["name"].as_str().unwrap(),
                diff.join(", ")
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
