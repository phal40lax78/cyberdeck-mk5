//! The phone's list of chats and folders, not as the overlay has them, with
//! each chat's folder and mode. The index is synced by the
//! caller.
//!
//! [build_list] writes nothing but the scratch copy of agy's database that
//! [agysums] makes under data/. Vector: native/vectors/phone-list.json.

use crate::agysums::{self, Summaries, Summary};
use crate::askhook::config::max_mode;
use crate::autoscan::Env;
use crate::autoscan::read::{EPOCH_TICKS, ticks_of};
use crate::autoscan::row::row_by_id;
use crate::codexinfo::chat_info;
use crate::config::read_config;
use crate::copilot;
use crate::jobs::get_jobs;
use crate::jobstore::NewRow;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::index::{IndexRow, index_rows};
use crate::live::tail::read_chunk_in;
use crate::live::types::Entry;
use crate::paths::{Paths, folder_key};
use crate::phoneboard::{
    Board, as_folder, chat_acts, console_folders, field, first8, folder_there, job_holds,
    other_home, seq, split_path,
};
use crate::phonejob::{limit_phone_mode, phone_sandbox_ok};
use crate::replystate::Pick;
use crate::runpre::agy_store;
use crate::tailscan::last_mode;
use crate::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use crate::title::format_title;
use crate::transcript::cwds;
use chrono::DateTime;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The read size of a transcript's end, as the chat's meta
/// read asks it.
const CHUNK: u64 = 262_144;
/// The CLI's store under `.gemini`.
const AGY_CLI: &str = "antigravity-cli";

/// A file's `LastWriteTimeUtc.Ticks`; None where it is not there.
fn written(path: &Path) -> Option<i64> {
    let m = fs::metadata(path).ok()?;
    Some(ticks_of(m.modified().ok()?))
}

// ---------------------------------------------------------------- meta

/// What a chat's meta says of it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Meta {
    cwd: Option<String>,
    mode: Option<String>,
}

/// The chats' meta cache, by path and write
/// time: kept from one [build_list] to the next, so an unchanged chat is read
/// once. A chat whose meta is in doubt is not kept: a retry can clear it (a
/// copy of agy's database that failed, say).
#[derive(Default)]
pub struct Metas {
    by_chat: HashMap<String, Meta>,
    /// agy's summaries by store, one copy of its db for all of a store's
    /// chats; one that did not read is not kept
    agy: HashMap<String, Summaries>,
}

impl Metas {
    /// The summary of the chat `id` of the store `home`; None where it cannot
    /// be told.
    fn summary(&mut self, data: &Path, home: &Path, id: &str, fl: Flavour) -> Option<Summary> {
        let key = home.to_string_lossy().to_lowercase();
        if let Some(s) = self.agy.get(&key) {
            return s.known(id);
        }
        let s = agysums::summaries(data, home, fl);
        let sum = s.known(id);
        if !s.failed {
            self.agy.insert(key, s);
        }
        sum
    }
}

/// What the list reads beside data/.
pub struct ListIn<'a> {
    pub paths: &'a Paths,
    /// `$script:ChatClaudeHome`
    pub claude_home: &'a Path,
    /// `$HOME`
    pub user_home: &'a Path,
    /// the `.gemini` folder
    pub gemini_home: &'a Path,
    /// the registry's live sessions
    /// ([live_sessions](crate::live::registry::live_sessions) over
    /// `claude_home`), none where it cannot be read
    pub live: &'a [Entry],
    pub fl: Flavour,
    pub zone: Zone,
}

/// A chat of the list, from the index or described from its transcript.
struct Row {
    provider: String,
    id: String,
    title: String,
    path: String,
    /// the index's `Cwd`
    cwd: Option<String>,
    /// when it was last at work, else its file's write time
    when: Option<Instant>,
    mtime: i64,
}

fn from_ticks(t: i64) -> Option<Instant> {
    let t = t.checked_sub(EPOCH_TICKS)?;
    let nanos = u32::try_from(t.rem_euclid(10_000_000) * 100).ok()?;
    DateTime::from_timestamp(t.div_euclid(10_000_000), nanos)
}

impl Row {
    fn indexed(r: &IndexRow, i: &ListIn) -> Row {
        Row {
            provider: r.provider.clone(),
            id: r.id.clone(),
            title: r.title.clone(),
            path: r.path.clone(),
            cwd: r.cwd.clone(),
            when: parse_stamp_in(&r.when, i.fl, i.zone).or_else(|| from_ticks(r.mtime)),
            mtime: r.mtime,
        }
    }

    fn found(n: NewRow) -> Row {
        let mtime = written(Path::new(&n.path)).unwrap_or(0);
        Row {
            provider: n.provider,
            id: n.id,
            title: n.title,
            path: n.path,
            cwd: None,
            when: n.when.or_else(|| from_ticks(mtime)),
            mtime,
        }
    }
}

/// The folder and mode of one chat: a bounded read, never the whole
/// transcript. Err where they cannot be told.
// Deferred: DEFERRED.md "Codex chats on the phone board"
fn read_meta(i: &ListIn, r: &Row, metas: &mut Metas) -> Result<Meta, String> {
    let fl = i.fl;
    let data = Path::new(&i.paths.data);
    let file = Path::new(&r.path);
    let meta = if ieq(&r.provider, "codex") {
        if r.path.is_empty() || !file.exists() {
            // no rollout: no folder, and the sandbox a job would be given
            Meta {
                cwd: None,
                mode: Some("workspace-write".into()),
            }
        } else {
            let env = Env {
                fl,
                zone: i.zone,
                claude_home: i.claude_home.to_path_buf(),
            };
            let row = NewRow {
                provider: "codex".into(),
                id: r.id.clone(),
                title: r.title.clone(),
                titled: String::new(),
                group: String::new(),
                path: r.path.clone(),
                when: None,
            };
            // Err too for a rollout that names no folder: its sandbox may be
            // known all the same, which this reader does not give
            let info = chat_info(i.paths, &row, &env)
                .and_then(Result::ok)
                .ok_or("a Codex chat's folder and sandbox could not be read")?;
            Meta {
                cwd: Some(info.cwd),
                mode: info.mode,
            }
        }
    } else if ieq(&r.provider, "antigravity") {
        let home = agy_store(&r.path)
            .map_or_else(|| i.gemini_home.join(AGY_CLI), |s| PathBuf::from(s.home));
        let sum = metas
            .summary(data, &home, &r.id, fl)
            .ok_or("Antigravity's list of chats could not be read")?;
        Meta {
            cwd: sum.cwd.filter(|c| !c.is_empty()).or_else(|| r.cwd.clone()),
            mode: Some("default".into()),
        }
    } else if ieq(&r.provider, "copilotcli") {
        let cwd = copilot::workspace(file, fl)
            .remove("cwd")
            .filter(|c| !c.is_empty());
        Meta {
            cwd: cwd.or_else(|| r.cwd.clone()),
            mode: Some("default".into()),
        }
    } else {
        match read_chunk_in(file, CHUNK, fl) {
            Some(c) => Meta {
                cwd: cwds(&format!("{}\n{}", c.head, c.tail), fl).pop(),
                mode: last_mode(if c.tail.is_empty() { &c.head } else { &c.tail }),
            },
            None => Meta::default(),
        }
    };
    Ok(meta)
}

impl Metas {
    fn get(&mut self, i: &ListIn, r: &Row) -> Result<Meta, String> {
        let key = format!("{}|{}", r.path, r.mtime);
        if let Some(m) = self.by_chat.get(&key) {
            return Ok(m.clone());
        }
        let m = read_meta(i, r, self)?;
        if self.by_chat.len() > 500 {
            self.by_chat.clear();
        }
        self.by_chat.insert(key, m.clone());
        Ok(m)
    }
}

// ---------------------------------------------------------------- the list

/// What the registry says of one open chat.
struct Open {
    sid: String,
    state: String,
    terminal: bool,
}

/// The chats open in VS Code or a terminal, one for each id, in the
/// registry's order.
fn open_chats(live: &[Entry]) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for e in live {
        if (!e.kind.is_empty() && !ieq(&e.kind, "interactive")) || e.session_id.is_empty() {
            continue;
        }
        let at_work = ieq(&e.status, "waiting") || ieq(&e.status, "busy");
        let state = if at_work { e.status.as_str() } else { "idle" }.to_string();
        let terminal = !e.entrypoint.is_empty() && !ieq(&e.entrypoint, "claude-vscode");
        match out.iter_mut().find(|o| ieq(&o.sid, &e.session_id)) {
            Some(o) => {
                o.state = state;
                o.terminal |= terminal;
            }
            None => out.push(Open {
                sid: e.session_id.clone(),
                state,
                terminal,
            }),
        }
    }
    out
}

/// The list's body with a key in every `h`, as
/// [set_handles](crate::phoneboard::set_handles) takes it, and what each key
/// stands for. The index is not synced here. With `strict`, a chat whose
/// folder and mode are in doubt is an Err; without, an Antigravity one has the
/// folder of its index row, and any other has neither - even a Codex rollout
/// with no cwd (whose sandbox is known) and a chat at a drive's root. The
/// strict build declines these, so it shows only for a chat that changed, or
/// came into the index, between that build and this one.
pub fn build_list(i: &ListIn, metas: &mut Metas, strict: bool) -> Result<Board, String> {
    let (fl, zone) = (i.fl, i.zone);
    let cap = max_mode(&read_config(&i.paths.config(), fl));
    let env = Env {
        fl,
        zone,
        claude_home: i.claude_home.to_path_buf(),
    };
    let claude_row = |id: &str| row_by_id(i.paths, &env, id, "claude", "", "");

    let index = index_rows(i.paths, fl);
    // a chat with no transcript is given back as the index's own row, which
    // keeps that row's time
    let row_of = |n: NewRow| {
        let kept = index
            .iter()
            .find(|r| ieq(&r.id, &n.id) && ieq(&r.provider, "claude"));
        match kept {
            Some(r) if !Path::new(&n.path).exists() => Row::indexed(r, i),
            _ => Row::found(n),
        }
    };
    let mut rows: Vec<Row> = index
        .iter()
        .filter(|r| {
            !r.id.is_empty()
                && !r.hidden
                && ["claude", "codex", "antigravity", "copilotcli"]
                    .iter()
                    .any(|p| ieq(&r.provider, p))
        })
        .map(|r| Row::indexed(r, i))
        .collect();
    let total = rows.len();
    rows.sort_by_key(|a| std::cmp::Reverse(a.when));
    rows.truncate(30);
    // a Claude chat whose file is gone is looked for again by its id
    for r in &mut rows {
        if ieq(&r.provider, "claude")
            && (r.path.is_empty() || !Path::new(&r.path).exists())
            && let Some(n) = claude_row(&r.id)
        {
            *r = row_of(n);
        }
    }
    let open = open_chats(i.live);
    for o in &open {
        if !rows.iter().any(|r| ieq(&r.id, &o.sid))
            && let Some(n) = claude_row(&o.sid)
        {
            rows.push(row_of(n));
        }
    }

    let jobs = get_jobs(&i.paths.queue_dir(), fl, zone);
    let home = other_home(i.claude_home, i.user_home);
    let mut items = Vec::new();
    let mut chats = Vec::new();
    let mut known: Vec<String> = Vec::new();
    for r in &rows {
        let sid = r.id.as_str();
        let meta = match metas.get(i, r) {
            Ok(m) => m,
            Err(e) if strict => return Err(e),
            Err(_) if ieq(&r.provider, "antigravity") => Meta {
                cwd: r.cwd.clone(),
                mode: Some("default".into()),
            },
            Err(_) => Meta::default(),
        };
        let cwd = meta.cwd.unwrap_or_default();
        if !cwd.is_empty() {
            known.push(cwd.clone());
        }
        let own = meta.mode.filter(|m| !m.is_empty());
        let (mode, capped) = match &own {
            None if ieq(&r.provider, "codex") => ("workspace-write".to_string(), false),
            None => (cap.clone(), false),
            Some(m) if ieq(&r.provider, "codex") => {
                if phone_sandbox_ok(m, &cap) {
                    (m.clone(), false)
                } else {
                    ("workspace-write".to_string(), true)
                }
            }
            Some(m) => {
                let lim = limit_phone_mode(m, &cap, &r.provider);
                (lim.mode, lim.capped)
            }
        };
        let claude = ieq(&r.provider, "claude");
        let pick = Pick {
            kind: "chat".into(),
            session_id: Some(sid.into()),
            provider: Some(r.provider.clone()),
            path: Some(r.path.clone()),
            cwd: Some(cwd.clone()),
            title: Some(r.title.clone()),
            home: claude.then(|| home.clone()),
            ..Pick::default()
        };
        let key = format!("chat|{sid}");
        items.push((key.clone(), pick));

        let mine: Vec<&Value> = jobs
            .iter()
            .filter(|j| ieq(&to_ps_string(get(Some(j), "sessionId")), sid))
            .collect();
        let state_is = |j: &Value, s: &str| ieq(&to_ps_string(get(Some(j), "state")), s);
        let needs = match mine.iter().find(|j| state_is(j, "needs-input")) {
            Some(j) => seq(j)?,
            None => 0,
        };
        let queued = mine.iter().filter(|j| state_is(j, "queued")).count();
        let at = open.iter().find(|o| ieq(&o.sid, sid));
        let live = at.map_or("", |o| o.state.as_str());
        let acts = if claude {
            let place = if at.is_some_and(|o| o.terminal) {
                "terminal"
            } else {
                ""
            };
            let held = mine.iter().any(|j| job_holds(j));
            chat_acts(None, &cwd, place, sid, held, live)
        } else {
            Vec::new()
        };
        let (leaf, parent) = if cwd.is_empty() {
            (String::new(), Some(String::new()))
        } else {
            split_path(cwd.trim_end_matches(['\\', '/']), fl)
        };
        chats.push(json!({"h": key, "id": first8(sid), "p": r.provider,
            "t": format_title(&r.title, 60), "f": leaf, "w": parent, "m": mode,
            "mc": capped, "known": own.is_some(), "a": r.when.map(stamp_utc),
            "live": live, "q": queued, "ni": needs, "acts": acts}));
    }

    known.extend(console_folders(i.paths, fl)?);
    for j in &jobs {
        if truthy(get(Some(j), "cwd")) {
            known.push(field(j, "cwd", fl)?);
        }
    }
    let mut folders = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for c in &known {
        let dir = c.trim_end_matches(['\\', '/']);
        if dir.is_empty() || folders.len() >= 15 {
            continue;
        }
        let k = folder_key(dir);
        // a folder from a transcript can be a share, asleep: not asked
        if seen.iter().any(|s| ieq(s, &k)) || !folder_there(&as_folder(dir)) {
            continue;
        }
        seen.push(k.clone());
        let (leaf, parent) = split_path(dir, fl);
        let pick = Pick {
            kind: "folder".into(),
            cwd: Some(as_folder(dir).into_owned()),
            title: Some(leaf.clone()),
            ..Pick::default()
        };
        let key = format!("folder|{k}");
        items.push((key.clone(), pick));
        folders.push(json!({"h": key, "n": leaf, "w": parent}));
    }
    let more = total.saturating_sub(chats.len());
    let body = json!({"v": 3, "kind": "list", "ref": "", "ts": 0, "host": "", "cap": "",
        "newMode": "", "listen": "", "until": null, "compose": true, "left": 0,
        "chats": chats, "folders": folders, "more": more});
    Ok(Board { body, items })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::signals::guid;

    fn index(data: &Path, rows: &[[&str; 3]]) {
        let mut text = String::from("Provider,Path,Size,Mtime,Id\r\n");
        for [provider, path, id] in rows {
            text.push_str(&format!("{provider},{path},1,1,{id}\r\n"));
        }
        fs::write(data.join("chat-index.csv"), text).unwrap();
    }

    #[test]
    fn a_doubt_is_an_err_when_strict_and_no_meta_when_not() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        // a rollout that names no folder. Not the strict answer without
        // `strict` ([build_list]): it knows this one's sandbox
        let rollout = root.join("rollout.jsonl");
        fs::write(&rollout, "{}\n").unwrap();
        index(&data, &[["codex", rollout.to_str().unwrap(), "cx"]]);
        let claude_home = root.join(".claude");
        let gemini = root.join(".gemini");
        let i = ListIn {
            paths: &p,
            claude_home: &claude_home,
            user_home: &root,
            gemini_home: &gemini,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        };
        let mut metas = Metas::default();
        assert!(build_list(&i, &mut metas, true).is_err());
        let built = build_list(&i, &mut metas, false).expect("a list");
        let chat = &built.body["chats"][0];
        assert_eq!(chat["known"], false);
        assert_eq!(chat["m"], "workspace-write");
        assert_eq!(chat["f"], "");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_agy_chat_whose_database_does_not_read_has_its_rows_folder() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        let gemini = root.join(".gemini");
        let store = gemini.join(AGY_CLI);
        let id = "0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0001";
        let mut chat = store.join("brain").join(id);
        chat.extend([".system_generated", "logs"]);
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&chat).unwrap();
        chat.push("transcript.jsonl");
        fs::write(&chat, "{}\n").unwrap();
        fs::write(store.join("conversation_summaries.db"), "no database").unwrap();
        let i = ListIn {
            paths: &p,
            claude_home: &root,
            user_home: &root,
            gemini_home: &gemini,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        };
        let folder_of = |cwd: &str| {
            let text = format!(
                "Provider,Path,Size,Mtime,Id,Cwd\r\nantigravity,{},1,1,{id},{cwd}\r\n",
                chat.display()
            );
            fs::write(data.join("chat-index.csv"), text).unwrap();
            assert!(build_list(&i, &mut Metas::default(), true).is_err());
            let built = build_list(&i, &mut Metas::default(), false).expect("a list");
            let pick = built.items[0].1.cwd.clone().unwrap();
            (built.body["chats"][0]["f"].clone(), pick)
        };
        let app = if cfg!(windows) {
            "C:\\work\\app"
        } else {
            "/work/app"
        };
        assert_eq!(folder_of(app), (json!("app"), app.into()));
        // the rest is of drives, which Windows alone has
        if !cfg!(windows) {
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        // a drive's root is named by its drive
        assert_eq!(folder_of("C:\\"), (json!("C:"), "C:\\".into()));
        // and as a folder for a new chat, known by a job, it keeps its root's
        // separator: `C:` alone is wherever a process is on that drive
        fs::create_dir_all(p.queue_dir()).unwrap();
        let job = r#"{"id":"j1","seq":1,"state":"queued","cwd":"C:\\"}"#;
        fs::write(p.queue_dir().join("j1.json"), job).unwrap();
        let built = build_list(&i, &mut Metas::default(), false).expect("a list");
        let folder = built.items.iter().find(|(_, p)| p.kind == "folder");
        let cwd = folder.and_then(|f| f.1.cwd.as_deref());
        assert_eq!(cwd, Some("C:\\"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_doubt_is_read_again() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        let rollout = root.join("rollout.jsonl");
        fs::write(&rollout, "{}\n").unwrap();
        index(&data, &[["codex", rollout.to_str().unwrap(), "cx"]]);
        let i = ListIn {
            paths: &p,
            claude_home: &root,
            user_home: &root,
            gemini_home: &root,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        };
        let mut metas = Metas::default();
        assert!(build_list(&i, &mut metas, true).is_err());
        // the same path and write time in the index, now with a folder
        let meta = r#"{"type":"session_meta","payload":{"cwd":"C:\\work\\app"}}"#;
        fs::write(&rollout, format!("{meta}\n")).unwrap();
        let built = build_list(&i, &mut metas, true).expect("a list");
        assert_eq!(built.body["chats"][0]["f"], "app");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_cache_is_emptied_once_past_500() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        index(&data, &[["claude", "", "cl"]]);
        let i = ListIn {
            paths: &p,
            claude_home: &root,
            user_home: &root,
            gemini_home: &root,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        };
        let mut metas = Metas::default();
        for n in 0..501 {
            metas.by_chat.insert(format!("old{n}"), Meta::default());
        }
        build_list(&i, &mut metas, true).expect("a list");
        assert_eq!(metas.by_chat.len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_pick_of_the_default_home_has_none() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        index(&data, &[["claude", "", "cl"]]);
        let claude_home = root.join(".claude");
        let i = ListIn {
            paths: &p,
            claude_home: &claude_home,
            user_home: &root,
            gemini_home: &root,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        };
        let built = build_list(&i, &mut Metas::default(), true).expect("a list");
        assert_eq!(built.items[0].1.home, Some(None));
        fs::remove_dir_all(&root).unwrap();
    }

    /// A list's surroundings, every home under `root`.
    fn list_in<'a>(p: &'a Paths, claude_home: &'a Path, root: &'a Path) -> ListIn<'a> {
        ListIn {
            paths: p,
            claude_home,
            user_home: root,
            gemini_home: root,
            live: &[],
            fl: Flavour::Desktop,
            zone: Zone::Local,
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_on_another_machine_is_offered_without_a_look_at_it() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        fs::create_dir_all(p.queue_dir()).unwrap();
        // no such host: a look at it would not find it
        let job = json!({"id": "j1", "seq": 1, "state": "queued",
            "cwd": "\\\\nohost.invalid\\share\\farproj"});
        fs::write(p.queue_dir().join("j1.json"), job.to_string()).unwrap();
        let i = list_in(&p, &root, &root);
        let built = build_list(&i, &mut Metas::default(), true).expect("a list");
        assert_eq!(built.body["folders"][0]["n"], "farproj");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_list_is_ordered_by_when_each_chat_was_last_at_work() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        let file = |name: &str| {
            let f = root.join(name);
            fs::write(&f, "{}\n").unwrap();
            f.to_str().unwrap().to_string()
        };
        // the one only opened since has the later write time
        let text = format!(
            "Provider,Path,Size,Mtime,Id,When\r\n\
             claude,{},1,638950000000000000,opened,2026-10-15T10:00:00.0000000Z\r\n\
             claude,{},1,638900000000000000,said,2026-10-15T11:00:00.0000000Z\r\n",
            file("opened.jsonl"),
            file("said.jsonl")
        );
        fs::write(data.join("chat-index.csv"), text).unwrap();
        let i = list_in(&p, &root, &root);
        let built = build_list(&i, &mut Metas::default(), true).expect("a list");
        let chats = &built.body["chats"];
        assert_eq!(chats[0]["id"], "said", "{chats}");
        assert_eq!(chats[1]["id"], "opened", "{chats}");
        let at = chats[1]["a"].as_str().unwrap();
        assert!(at.starts_with("2026-10-15T10:00:00"), "{at}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_chat_that_moved_with_its_folders_rename_is_found_where_it_is_now() {
        let root = std::env::temp_dir().join(format!("phonelist-{}", guid()));
        let p = Paths::new(root.to_str().unwrap());
        let data = PathBuf::from(&p.data);
        fs::create_dir_all(&data).unwrap();
        let id = "7c7c7c7c-7c7c-47c7-87c7-7c7c7c7c7c03";
        let claude_home = root.join(".claude");
        let old = claude_home.join("projects").join("projBoard");
        let new = claude_home.join("projects").join("renamed-projBoard");
        fs::create_dir_all(&new).unwrap();
        let cwd = root.join("app");
        let line = json!({"type": "user", "permissionMode": "plan", "cwd": cwd,
            "sessionId": id, "timestamp": "2026-10-15T10:00:00.000Z",
            "message": {"role": "user", "content": "hi"}});
        let moved = new.join(format!("{id}.jsonl"));
        fs::write(&moved, format!("{line}\n")).unwrap();
        // the index not synced since
        let gone = old.join(format!("{id}.jsonl"));
        index(&data, &[["claude", gone.to_str().unwrap(), id]]);
        let i = list_in(&p, &claude_home, &root);
        let built = build_list(&i, &mut Metas::default(), true).expect("a list");
        let chat = &built.body["chats"][0];
        assert_eq!(chat["f"], "app", "{chat}");
        assert_eq!(chat["m"], "plan", "{chat}");
        assert_eq!(chat["known"], true, "{chat}");
        let pick = &built.items[0].1;
        assert_eq!(pick.path.as_deref(), moved.to_str());
        fs::remove_dir_all(&root).unwrap();
    }
}
