//! native/vectors/phone-list.json: the list
//! [chatq_core::phonelist::build_list] makes, the handles it registers and its
//! header, against both PowerShells' frozen answers. The answer's paths are
//! written with `/`.

#![cfg(windows)]

mod common;

use chatq_core::config::read_config;
use chatq_core::fsx::read_json;
use chatq_core::live::transcript::slug_in;
use chatq_core::live::types::Entry;
use chatq_core::paths::{Paths, join};
use chatq_core::phoneboard::{self, Header};
use chatq_core::phonelist::{ListIn, Metas, build_list};
use chatq_core::random::random_name;
use chatq_core::replyconfig;
use chatq_core::replystate::{self, pick_len};
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(0).unwrap())
}

fn now() -> Instant {
    DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

/// `t` with `from`, in any ASCII case, made `to`.
fn swap(t: &str, from: &str, to: &str) -> String {
    let (low, want) = (t.to_ascii_lowercase(), from.to_ascii_lowercase());
    let (mut out, mut i) = (String::new(), 0);
    while let Some(at) = low[i..].find(&want) {
        out.push_str(&t[i..i + at]);
        out.push_str(to);
        i += at + want.len();
    }
    out.push_str(&t[i..]);
    out
}

/// The list of one case, its files under `dir`/data, which is %ROOT%.
fn list(case: &Case, fl: Flavour, dir: &Path) -> Result<Value, String> {
    let input = &case.input;
    let paths = Paths::new(&dir.to_string_lossy());
    let data = PathBuf::from(&paths.data);
    fs::create_dir_all(&data).unwrap();
    let root = paths.data.replace('\\', "/");
    let slug = slug_in(&join(&paths.data, "work"), fl);
    for d in input["dirs"].as_array().unwrap() {
        fs::create_dir_all(join(&paths.data, d.as_str().unwrap())).unwrap();
    }
    for f in input["files"].as_array().unwrap() {
        let name = f["name"].as_str().unwrap().replace("%SLUG%", &slug);
        let name = name.strip_prefix("data/").unwrap_or(&name);
        let path = PathBuf::from(join(&paths.data, name));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = f["text"].as_str().unwrap();
        fs::write(path, text.replace("%ROOT%", &root).replace("%SLUG%", &slug)).unwrap();
    }
    let s = |v: &Value| v.as_str().unwrap().to_string();
    let live: Vec<Entry> = input["live"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| Entry {
            session_id: s(&e["sessionId"]),
            status: s(&e["status"]),
            kind: s(&e["kind"]),
            entrypoint: s(&e["entrypoint"]),
            ..Entry::default()
        })
        .collect();

    let now = now();
    let cfg = read_config(&paths.config(), fl);
    let rc = replyconfig::read_in(&cfg, now, fl, zone());
    let claude = PathBuf::from(join(&paths.data, "claude"));
    let gemini = PathBuf::from(join(&paths.data, "gemini"));
    let user_home = dir.join("home");
    let list_in = ListIn {
        paths: &paths,
        claude_home: &claude,
        user_home: &user_home,
        gemini_home: &gemini,
        live: &live,
        fl,
        zone: zone(),
    };
    let built = build_list(&list_in, &mut Metas::default(), true)?;

    let hours = rc.hours.filter(|h| *h != 0.0).unwrap_or(12.0);
    let mut items = built.items.clone();
    for (_, pick) in &mut items {
        pick_len(pick, &claude, fl);
    }
    let mut n = 0u16;
    let mut name = || {
        n += 1;
        random_name(&[(n % 32) as u8, (n / 32) as u8, 0, 0, 0, 0])
    };
    let map = replystate::use_state(&paths, hours, now, fl, zone(), |s| {
        s.register_picks(&items, now, hours, &mut name)
    })
    .map_err(|e| e.to_string())?;
    let mut body = built.body;
    phoneboard::set_handles(&mut body, &map);
    let st = replystate::read(&paths.replies(), fl, zone()).map_err(|e| e.to_string())?;
    phoneboard::complete_header(
        &mut body,
        &Header {
            paths: &paths,
            cfg: &cfg,
            cid: input["cid"].as_str().unwrap(),
            host: "%HOST%",
            new_mode: &rc.new_mode,
            compose: rc.compose,
            down_per_day: rc.down_per_day,
            state: Some(&st),
            now,
            fl,
            zone: zone(),
        },
    );
    body["ts"] = 0.into();

    // each handle back to the key it stands for
    for part in ["chats", "folders"] {
        for row in body[part].as_array_mut().into_iter().flatten() {
            let found = map.iter().find(|(_, handle)| row["h"] == handle.as_str());
            row["h"] = found.map_or(Value::Null, |(k, _)| k.as_str().into());
        }
    }
    let saved = read_json(&paths.replies(), fl).ok_or("no replies.json")?;
    let mut picks = Map::new();
    let mut sorted = map.clone();
    sorted.sort();
    for (key, handle) in sorted {
        let mut rec = saved["picks"][&handle].clone();
        let m = rec.as_object_mut().unwrap();
        m.remove("at");
        m.remove("expires");
        let pick = st.pick(&handle).ok_or("a handle with no record")?;
        let until = pick.expires.map(|x| (x - now).num_seconds());
        m.insert("until".into(), until.into());
        // a transcript names the scratch folder, so its length is this run's
        let len = rec["path"].as_str().and_then(|p| fs::metadata(p).ok());
        if len.is_some_and(|m| rec["len"] == m.len()) {
            rec["len"] = "size".into();
        }
        picks.insert(key, rec);
    }
    let text = json!({"body": body, "picks": picks}).to_string();
    let text = text.replace("\\\\", "/");
    // %SLUG% of an answer is the scratch folder's own, so %ROOT%/work's
    // project reads %SLUG%-work
    let own = slug_in(&paths.data, fl);
    let text = swap(&swap(&text, &own, "%SLUG%"), &root, "%ROOT%");
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[test]
fn every_list_is_built_as_powershell_builds_it() {
    let cases = common::load("phone-list");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/phone_list_vectors");
    let root = std::path::absolute(&root).unwrap();
    let mut report = Report::new("phone-list.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{i:03}-{}", common::edition(fl)));
            let _ = fs::remove_dir_all(&dir);
            let want = case.expect(fl);
            let got = list(case, fl, &dir).unwrap_or_else(|e| json!({"error": e}));
            let body = common::same_ordered(&got["body"], &want["body"]);
            if body && common::same(&got["picks"], &want["picks"]) {
                report.pass();
            } else {
                let part = if body { "picks" } else { "body" };
                report.fail(
                    case,
                    fl,
                    format!("{part} differs:\n got {got}\nwant {want}"),
                );
            }
        }
    }
    report.finish();
}
