//! chatrm, chatarchive, chatrestore and chatclean: which chats are meant,
//! the questions, and the words. The delete, the archive and the restore are
//! [chatq_overlay_collect::remove]'s, the same the overlay's buttons use.

use crate::ask;
use crate::out::{self, Colour};
use crate::req::{Request, TEST_ROOT};
use chatq_core::json::ieq;
use chatq_core::live::index::read_index;
use chatq_core::time::{Flavour, Zone, parse_text};
use chatq_overlay_collect::index;
use chatq_overlay_collect::paths;
use chatq_overlay_collect::remove::putaway::{self, Archived};
use chatq_overlay_collect::remove::shell::{self, Done};
use chatq_overlay_collect::remove::store::{self, Reload};
use chatq_overlay_collect::remove::take::{self, Ai, Chat, Places};
use chatq_overlay_collect::remove::{RemoveEnv, RemoveSeams};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

struct World {
    env: RemoveEnv,
    seams: RemoveSeams,
    places: Places,
    homes: index::Homes,
    data: PathBuf,
    fl: Flavour,
}

fn world(r: &Request) -> World {
    let fl = r.flavour();
    let data = PathBuf::from(r.paths().data);
    let claude = if r.claude.is_empty() {
        paths::claude_home()
    } else {
        PathBuf::from(&r.claude)
    };
    let mut env = RemoveEnv::new(&data, claude.clone(), fl, Zone::Local);
    env.env.codex_home = paths::codex_home();
    env.env.copilot_home = paths::copilot_home();
    env.env.user_home = paths::user_home();
    let agy_env = chatq_core::clifind::Env::process(&env.env.user_home, &claude);
    let mut places = Places {
        gemini: paths::gemini_home(),
        code_user: paths::code_user(),
        agy: chatq_core::clifind::exe_pick("antigravity", &agy_env).map(|p| p.path.into()),
    };
    let homes = index::Homes {
        claude,
        codex: env.env.codex_home.clone(),
        gemini: places.gemini.clone(),
        copilot: env.env.copilot_home.clone(),
        code_user: places.code_user.clone(),
    };
    let mut seams = RemoveSeams::real();
    // under the test root alone: a folder there stands for the bin, the
    // processes are those its procs.json lists, and no agy of this machine
    // is started
    if let Some(root) = std::env::var_os(TEST_ROOT).filter(|v| !v.is_empty()) {
        let bin = PathBuf::from(&root).join("bin");
        let listed = PathBuf::from(&root).join("procs.json");
        seams.bin = Arc::new(move |p: &Path, _: &[&Path]| {
            std::fs::create_dir_all(&bin)?;
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let mut n = 0;
            while bin.join(format!("{n}-{name}")).exists() {
                n += 1;
            }
            std::fs::rename(p, bin.join(format!("{n}-{name}")))
        });
        seams.keep = seams.bin.clone();
        seams.takes = Arc::new(|_| true);
        seams.procs = Arc::new(move || {
            let text = std::fs::read(&listed).unwrap_or_default();
            Some(serde_json::from_slice(&text).unwrap_or_default())
        });
        places.agy = std::env::var_os("CHATQ_ANTIGRAVITY").map(PathBuf::from);
    }
    World {
        env,
        seams,
        places,
        homes,
        data,
        fl,
    }
}

// ---------------------------------------------------------------- the list

#[derive(Clone, Debug)]
struct Row {
    ai: Ai,
    id: String,
    title: String,
    group: String,
    cwd: String,
    path: PathBuf,
    /// the chat's own stamp
    when: String,
    size: u64,
    /// no first message
    blank: bool,
    hidden: bool,
}

impl Row {
    fn chat(&self) -> Chat<'_> {
        Chat {
            ai: self.ai,
            id: &self.id,
            path: &self.path,
            title: &self.title,
        }
    }

    fn id8(&self) -> &str {
        self.id.get(..8).unwrap_or(&self.id)
    }
}

/// The names `-Provider` gives, else every AI in the PowerShell's order.
fn wanted(r: &Request) -> Vec<Ai> {
    let named: Vec<&str> = r
        .args
        .get("Provider")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if named.is_empty() {
        return Ai::ALL.to_vec();
    }
    named.iter().filter_map(|n| Ai::parse(n)).collect()
}

/// The index synced, then its rows; VS Code's own chats are
/// read where they lie.
fn load(w: &World, ais: &[Ai]) -> Vec<Row> {
    let ask = index::Ask {
        names: ais
            .iter()
            .filter_map(|a| index::Provider::parse(a.name()))
            .collect(),
        force: false,
    };
    if !ask.names.is_empty() {
        let done = index::sync_ask(&w.data, &w.homes, &w.env.env, chrono::Utc::now(), &ask);
        if let Some(why) = done.save_error {
            out::error(&format!("  {why}"));
        }
    }
    let bytes = std::fs::read(&w.env.index_path).unwrap_or_default();
    let rows: Vec<Row> = read_index(&bytes, w.fl)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let ai = Ai::parse(&r.provider)?;
            let path = PathBuf::from(&r.path);
            let size = u64::try_from(r.size).unwrap_or(0);
            // a VS Code chat can show no first message and still hold one
            let blank = if ai == Ai::Copilot {
                index::copilot_is_empty(&path, size, w.fl)
            } else {
                r.first.is_empty()
            };
            (ais.contains(&ai) && path.is_file()).then(|| Row {
                ai,
                id: r.id,
                title: r.title,
                group: r.group,
                cwd: r.cwd.unwrap_or_default(),
                path,
                when: r.when,
                size,
                blank,
                hidden: r.hidden,
            })
        })
        .collect();
    rows
}

fn read_value(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(bytes).ok()
}

/// Whether a ghost is one still, from the files as they are now. False
/// where that cannot be told.
fn still_blank(w: &World, x: &Row) -> bool {
    match x.ai {
        Ai::Copilot => std::fs::metadata(&x.path)
            .is_ok_and(|m| index::copilot_is_empty(&x.path, m.len(), w.fl)),
        Ai::Claude => index::is_ghost(x.ai.name(), &x.path, w.fl),
        Ai::Codex => take::codex_empty(&w.env.env.codex_home, &x.path, w.fl),
        _ => false,
    }
}

/// Whether a row is in the project.
fn in_project(row: &Row, cwd: &str, fl: Flavour) -> bool {
    if row.group.is_empty() {
        return false;
    }
    let full = cwd.trim_end_matches(['\\', '/']);
    if row.ai == Ai::Claude {
        return ieq(&row.group, &chatq_core::live::transcript::slug_in(full, fl));
    }
    if row.ai != Ai::Copilot && !row.cwd.is_empty() {
        let key = chatq_core::paths::folder_key;
        return ieq(&key(&row.cwd), &key(cwd));
    }
    let leaf = full.rsplit(['\\', '/']).next().unwrap_or(full);
    ieq(&row.group, leaf)
}

/// The chats whose title matches.
fn by_title(rows: Vec<Row>, needle: &str, r: &Request) -> Vec<Row> {
    let mine = !r.flag("AllProjects") && rows.iter().any(|x| in_project(x, &r.cwd, r.flavour()));
    let needle = needle.to_uppercase();
    rows.into_iter()
        .filter(|x| !mine || in_project(x, &r.cwd, r.flavour()))
        .filter(|x| !x.hidden && x.title.to_uppercase().contains(&needle))
        .collect()
}

/// An id or part of one: six hex digits and on.
fn id_like(t: &str) -> bool {
    let (head, tail) = t.split_once('-').unwrap_or((t, ""));
    head.len() >= 6
        && head.bytes().all(|b| b.is_ascii_hexdigit())
        && tail.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn whole_id(t: &str) -> bool {
    t.len() == 36
        && t.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// What an id is looked for in: the file's name, or the folder that is
/// named by it.
fn base_of(ai: Ai, path: &Path) -> String {
    let named = match ai {
        Ai::Antigravity => path.ancestors().nth(3).and_then(Path::file_name),
        Ai::CopilotCli => path.parent().and_then(Path::file_name),
        _ => path.file_stem(),
    };
    named
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn base_holds(ai: Ai, path: &Path, id: &str) -> bool {
    // Gemini CLI's file name holds the id's first 8 characters alone
    let key = if ai == Ai::Gemini {
        id.get(..8).unwrap_or(id)
    } else {
        id
    };
    base_of(ai, path)
        .to_lowercase()
        .contains(&key.to_lowercase())
}

/// The chats an id names, each with every file it has.
fn by_id(rows: &[Row], id: &str) -> Vec<Vec<Row>> {
    let mut chats: Vec<(String, Vec<Row>)> = Vec::new();
    for x in rows {
        if !base_holds(x.ai, &x.path, id)
            || x.ai == Ai::Gemini && !x.id.to_lowercase().starts_with(&id.to_lowercase())
        {
            continue;
        }
        // one chat can have two files; only a whole id says so
        let key = if whole_id(&x.id) {
            format!("{}|{}", x.ai.name(), x.id.to_lowercase())
        } else {
            x.path.to_string_lossy().into_owned()
        };
        match chats.iter_mut().find(|(k, _)| *k == key) {
            Some((_, files)) => files.push(x.clone()),
            None => chats.push((key, vec![x.clone()])),
        }
    }
    chats.into_iter().map(|(_, f)| f).collect()
}

// ---------------------------------------------------------------- the lines

/// A chat's age in words.
fn age(when: &str, fl: Flavour) -> String {
    let Some(t) = parse_text(when, fl) else {
        return "?".into();
    };
    let s = (chrono::Utc::now() - t).num_seconds();
    match s {
        _ if s < 60 => "now".into(),
        _ if s < 3600 => format!("{}m", s / 60),
        _ if s < 86400 => format!("{}h", s / 3600),
        _ if s < 2_592_000 => format!("{}d", s / 86400),
        _ if s < 31_536_000 => format!("{}mo", s / 2_592_000),
        _ => format!("{}y", s / 31_536_000),
    }
}

/// The picker's row: the command, the title, the age.
fn walk_line(cmd: &str, x: &Row, at: usize, of: usize, twin: bool, fl: Flavour) -> String {
    let tail = format!("  {}  {}/{of}", age(&x.when, fl), at + 1);
    let mut head = format!("  {cmd} '{}'", x.title.replace('\'', "''"));
    if twin {
        head += &format!("  {} {:.2}MB", x.group, x.size as f64 / 1_048_576.0);
    }
    let room = out::screen_width().saturating_sub(1 + out::cells(&tail));
    out::clipped(&head, room as i64) + &tail
}

/// One chat of a list.
fn list_line(x: &Row, fl: Flavour) -> String {
    let text = format!(
        "{} {:<8} {} {:>4} {:>6.2} MB",
        out::cell(&x.title, 52),
        x.ai.name(),
        out::cell(&x.group, 28),
        age(&x.when, fl),
        x.size as f64 / 1_048_576.0
    );
    out::clipped(&text, out::screen_width().saturating_sub(7) as i64)
}

/// One of several, or None. With no console the matches are listed and none
/// is taken.
fn pick_one(cmd: &str, rows: &[&Row], fl: Flavour) -> Option<usize> {
    let twin = |x: &Row| {
        rows.iter()
            .filter(|o| o.title == x.title && age(&o.when, fl) == age(&x.when, fl))
            .count()
            > 1
    };
    let line = |i: usize| walk_line(cmd, rows[i], i, rows.len(), twin(rows[i]), fl);
    if rows.len() == 1 {
        out::line(&line(0));
        return Some(0);
    }
    match ask::picker() {
        Some(mut keys) => ask::one_of(&mut keys, rows.len(), &line),
        None => {
            for x in rows {
                out::error(&format!("    {}  {}", x.id8(), list_line(x, fl)));
            }
            out::error("  which one? not asked: no console to ask on, so none (-Force takes all)");
            None
        }
    }
}

// ---------------------------------------------------------------- the act

/// Ctrl+C during a delete: the chat in hand is finished, the next not begun.
static STOP: AtomicBool = AtomicBool::new(false);

fn catch_ctrl_c() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::SetConsoleCtrlHandler;
        use windows::core::BOOL;
        unsafe extern "system" fn handler(_: u32) -> BOOL {
            STOP.store(true, Ordering::SeqCst);
            BOOL(1)
        }
        // SAFETY: a handler that lives as long as the process
        let _ = unsafe { SetConsoleCtrlHandler(Some(handler), true) };
    }
    #[cfg(unix)]
    {
        extern "C" fn handler(_: libc::c_int) {
            STOP.store(true, Ordering::SeqCst);
        }
        // SAFETY: the handler only stores a flag
        unsafe { libc::signal(libc::SIGINT, handler as *const () as libc::sighandler_t) };
    }
}

fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}

fn say_kept(title: &str, why: &str) {
    out::say(&format!("  KEPT     {title}"), Colour::Yellow);
    out::say(&format!("           {why}"), Colour::DarkGray);
}

/// What one take came to, said. True where the chat is gone.
fn said(title: &str, done: &Done, verb: &str) -> bool {
    if !done.taken.gone {
        say_kept(title, done.taken.why.as_deref().unwrap_or("kept"));
        return false;
    }
    if done.taken.partly {
        out::say(&format!("  deleted in part: {title}"), Colour::Yellow);
    } else {
        out::say(&format!("  {verb} {title}"), Colour::DarkGray);
    }
    for n in &done.taken.notes {
        out::say(&format!("           {n}"), Colour::DarkGray);
    }
    if !done.left.is_empty() {
        out::say(
            &format!(
                "           its tab in {} may still be open (its label is shared with another chat) - close it there",
                done.left.join(" and ")
            ),
            Colour::Yellow,
        );
    }
    true
}

/// What a run took, for the advice after it.
#[derive(Default)]
struct Took {
    n: usize,
    /// those a VS Code list shows: an Antigravity CLI chat is in none
    listed: usize,
    last: String,
    tabs: Vec<Value>,
    failed: bool,
}

impl Took {
    fn add(&mut self, x: &Row, done: Done, verb: &str) {
        self.failed |= done.taken.partly;
        if said(&x.title, &done, verb) {
            self.n += 1;
            self.last = x.title.clone();
            self.listed += usize::from(x.ai != Ai::Antigravity);
            self.tabs.extend(done.tabs);
        } else {
            self.failed = true;
        }
    }
}

/// Every chat of `chosen`, one after another. A Codex thread's later files
/// went with its first. `ghosts`: chatclean's, each asked whether it is
/// still empty just before it goes.
fn take_all(w: &World, r: &Request, chosen: &[Row], archive: bool, ghosts: bool) -> Took {
    catch_ctrl_c();
    let mut took = Took::default();
    let exe = archive.then(|| codex_exe(w)).flatten();
    let verb = if archive { "archived" } else { "deleted " };
    for x in chosen {
        if stopped() {
            out::error(&format!(
                "  stopped by Ctrl+C: {} done, the rest not touched",
                took.n
            ));
            took.failed = true;
            break;
        }
        if !x.path.exists() {
            continue;
        }
        if ghosts && !still_blank(w, x) {
            say_kept(
                &x.title,
                "it is no longer empty, or that cannot be told - kept.",
            );
            took.failed = true;
            continue;
        }
        let drop = r.flag("DropJobs");
        let done = if !archive {
            shell::delete(&w.env, &w.seams, &w.places, &x.chat(), drop, true)
        } else {
            match x.ai {
                Ai::Claude => shell::archive_claude(&w.env, &w.seams, &x.chat(), drop),
                Ai::Codex => putaway::archive_codex(
                    &w.env,
                    &w.seams,
                    exe.as_deref(),
                    &x.chat(),
                    &x.group,
                    drop,
                ),
                _ => {
                    let why = match x.ai {
                        Ai::Copilot => {
                            "VS Code archives Copilot chats itself - from the chat list there"
                        }
                        Ai::Gemini => "Gemini CLI chats are not archived yet - chatrm deletes one",
                        Ai::Antigravity => {
                            "Antigravity chats are not archived - chatrm deletes one, through agy"
                        }
                        _ => {
                            "Copilot CLI chats are not archived - delete it in Copilot CLI with /session delete"
                        }
                    };
                    say_kept(&x.title, why);
                    took.failed = true;
                    continue;
                }
            }
        };
        took.add(x, done, verb);
    }
    took
}

fn codex_exe(w: &World) -> Option<PathBuf> {
    let env = chatq_core::clifind::Env::process(&w.env.env.user_home, &w.homes.claude);
    chatq_core::clifind::exe_pick("codex", &env).map(|p| p.path.into())
}

/// Whether the chats are idle for this folder's project; under
/// -AllProjects for every folder the index knows, any one busy being busy.
fn idle(w: &World, r: &Request) -> Option<bool> {
    let live = shell::registry(&w.env, &w.seams).ok()?;
    let procs = w.seams.procs.clone();
    let claude = &w.env.env.claude_home;
    let mut cwds = vec![r.cwd.clone()];
    if r.flag("AllProjects") {
        let bytes = std::fs::read(&w.env.index_path).unwrap_or_default();
        for row in read_index(&bytes, w.fl).unwrap_or_default() {
            match row.cwd {
                Some(c) if !c.is_empty() && !cwds.iter().any(|x| ieq(x, &c)) => cwds.push(c),
                _ => {}
            }
        }
    }
    let mut all = None;
    for cwd in &cwds {
        let one = chatq_core::live::chatidle::chat_idle(
            &r.paths(),
            claude,
            claude,
            cwd,
            None,
            60,
            &live,
            &mut || procs(),
            chrono::Utc::now(),
            w.fl,
            Zone::Local,
        );
        match one {
            Some(false) => return Some(false),
            Some(true) => all = Some(true),
            None => {}
        }
    }
    all
}

/// The reload request, and whether
/// now is a safe moment for one. Said only while VS Code is up. `wait` stays
/// until the project is quiet, as chatrm and chatarchive do without -NoWait;
/// chatclean never waits.
fn advise(w: &World, r: &Request, took: &Took, kind: &str, wait: bool) {
    if took.n == 0 || took.listed == 0 {
        return;
    }
    let code = |n: &str| {
        if cfg!(target_os = "macos") {
            n == "Electron" || n.starts_with("Code Helper")
        } else {
            n.eq_ignore_ascii_case("Code")
        }
    };
    if !(w.seams.procs)().is_some_and(|l| l.iter().any(|p| code(&p.name))) {
        return;
    }
    let quiet = idle(w, r);
    let what = if took.n == 1 {
        took.last.clone()
    } else {
        format!("{} chats", took.n)
    };
    let req = Reload {
        kind,
        cwd: &r.cwd,
        title: &what,
        busy: quiet == Some(false),
        close_tabs: took.tabs.clone(),
    };
    let e = &w.env;
    store::write_reload(
        &e.reload_path,
        &e.signal_lock,
        &req,
        chrono::Utc::now(),
        e.env.zone,
        e.env.fl,
    );
    out::line("the session list is cached - reload to see it go:");
    out::line("  Ctrl+Shift+P > Developer: Reload Window");
    out::say(
        "  the window rewrites it as it reloads; that is watched for and taken back",
        Colour::DarkGray,
    );
    const SAFE: &str = "  all project chat is idle - safe to reload now";
    let cannot = "  cannot tell whether a chat is active - check it before reloading";
    if !wait {
        match quiet {
            Some(true) => out::say(SAFE, Colour::Green),
            Some(false) => out::say(
                "  a chat is still active - reload once it finishes",
                Colour::Yellow,
            ),
            None => {}
        }
        return;
    }
    let mut state = quiet;
    if state == Some(false) {
        out::say(
            "  waiting for project chat to go quiet for 60s - Ctrl+C to stop",
            Colour::DarkGray,
        );
        while state == Some(false) && !stopped() {
            std::thread::sleep(Duration::from_millis(500));
            for _ in 0..9 {
                if !stopped() {
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
            state = idle(w, r);
        }
    }
    match state {
        Some(true) => out::say(SAFE, Colour::Green),
        None => out::say(cannot, Colour::DarkGray),
        Some(false) => {}
    }
}

fn targets(r: &Request) -> Vec<String> {
    r.args
        .get("Target")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn blank(target: &str) -> bool {
    target.trim().trim_matches(['\'', '"']).trim().is_empty()
}

/// chatrm's and chatarchive's one path: ids or a title, the asking, then
/// each chat.
fn taking(r: &Request, archive: bool) -> i32 {
    let cmd = if archive { "chatarchive" } else { "chatrm" };
    let (done, nothing) = if archive {
        ("archived", "nothing archived")
    } else {
        ("deleted", "nothing deleted")
    };
    let targets = targets(r);
    let older = r.args.get("OlderThan").and_then(Value::as_i64);
    let force = r.flag("Force");
    let named = r
        .args
        .get("Provider")
        .and_then(Value::as_array)
        .is_some_and(|a| {
            a.iter()
                .any(|p| !p.as_str().is_some_and(|p| ieq(p, "claude")))
        });
    if older.is_some() && named {
        out::error(
            "  -OlderThan archives Claude chats only: Codex and Copilot keep their own, Gemini CLI and Antigravity chats are not archived",
        );
        return 1;
    }
    if r.flag("WhatIf") && older.is_none() {
        out::error("  -WhatIf works with -OlderThan only: nothing changed");
        return 1;
    }
    // a blank one is part of every title, so -Force would take them all
    if targets.iter().any(|t| blank(t)) || (targets.is_empty() && older.is_none()) {
        out::error(&format!(
            "usage: {cmd} <id>... | \"<title>\" [-Force] [-AllProjects] [-NoWait] [-DropJobs]"
        ));
        return 1;
    }
    let w = world(r);
    let fl = w.fl;
    let chosen: Vec<Row>;
    if let Some(days) = older {
        match old_chats(&w, r, &targets.join(" "), days) {
            Ok(rows) => chosen = rows,
            Err(code) => return code,
        }
    } else if targets.iter().all(|t| id_like(t)) {
        // every target is matched before anything goes: taking one chat
        // first would leave a later part of it and another with one match
        let ais = wanted(r);
        let rows = load(&w, &ais);
        let mut picked: Vec<Row> = Vec::new();
        let mut declined = false;
        let mut missing = false;
        for id in &targets {
            let unread: Vec<PathBuf> = if whole_id(id) {
                Vec::new()
            } else {
                ais.iter()
                    .flat_map(|a| {
                        index::unreadable(&w.homes, a.name())
                            .into_iter()
                            .filter(|p| base_holds(*a, p, id))
                            .collect::<Vec<_>>()
                    })
                    .collect()
            };
            let mut chats = by_id(&rows, id);
            if !unread.is_empty() {
                let list: Vec<String> = unread.iter().map(|p| p.display().to_string()).collect();
                let why = format!("cannot read {}", list.join(", "));
                if !force {
                    out::error(&format!(
                        "{why} - {id} may name more than one chat, so none is taken for it: type a whole id"
                    ));
                    declined = true;
                    continue;
                }
                out::error(&format!("{why} - left where it is"));
            } else if chats.is_empty() {
                out::error(&format!(
                    "no transcript for {id} - already deleted, or wrong id"
                ));
                missing = true;
                continue;
            }
            if chats.len() > 1 && !force {
                let heads: Vec<&Row> = chats.iter().map(|f| &f[0]).collect();
                match pick_one(cmd, &heads, fl) {
                    Some(i) => chats = vec![chats.swap_remove(i)],
                    None => {
                        declined = true;
                        continue;
                    }
                }
            }
            for x in chats.into_iter().flatten() {
                if !picked.iter().any(|p| p.path == x.path) {
                    picked.push(x);
                }
            }
        }
        if picked.is_empty() {
            if declined {
                out::line(nothing);
            }
            return i32::from(declined || missing);
        }
        chosen = picked;
    } else {
        let needle = targets.join(" ");
        let matched = by_title(load(&w, &wanted(r)), &needle, r);
        if matched.is_empty() {
            let here = if r.flag("AllProjects") {
                ""
            } else {
                " here - add -AllProjects to look wider"
            };
            out::error(&format!("no chat titled like '{needle}'{here}"));
            return 1;
        }
        // Titles match on substring, so one hit is not the right hit: a whole
        // title typed is a decision, a part of one a search
        let exact = matched.len() == 1 && matched[0].title.to_uppercase() == needle.to_uppercase();
        let picked = if force {
            matched
        } else if matched.len() == 1 && !exact {
            out::line("");
            out::say(
                &format!("  '{needle}' is part of this title, not all of it:"),
                Colour::Yellow,
            );
            out::line(&walk_line(cmd, &matched[0], 0, 1, false, fl));
            let ask = if archive { "archive it?" } else { "delete it?" };
            let yes = match ask::picker() {
                Some(mut keys) => ask::yes_or_enter(&mut keys, ask),
                None => ask::confirm(&format!("  {ask}"), true),
            };
            if yes { matched } else { Vec::new() }
        } else {
            let all: Vec<&Row> = matched.iter().collect();
            match pick_one(cmd, &all, fl) {
                Some(i) => vec![matched[i].clone()],
                None => Vec::new(),
            }
        };
        if picked.is_empty() {
            out::line(nothing);
            return 1;
        }
        chosen = picked;
    }
    let took = take_all(&w, r, &chosen, archive, false);
    advise(&w, r, &took, done, !r.flag("NoWait"));
    i32::from(took.failed)
}

/// `-OlderThan`: the Claude chats not written for so long, listed and asked
/// about once. Err the exit code where nothing is to be done.
fn old_chats(w: &World, r: &Request, needle: &str, days: i64) -> Result<Vec<Row>, i32> {
    let keep = read_value(&w.env.env.claude_home.join("settings.json"))
        .and_then(|v| v.get("cleanupPeriodDays")?.as_i64())
        .filter(|n| *n > 0 && *n <= i64::from(i32::MAX))
        .unwrap_or(30);
    out::say(
        &format!(
            "  Claude Code deletes chats idle over {keep} days (cleanupPeriodDays in settings.json)."
        ),
        Colour::DarkGray,
    );
    let secs = u64::try_from(days).unwrap_or(0) * 86400;
    let cut = SystemTime::now() - Duration::from_secs(secs);
    let wrote = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut old: Vec<(SystemTime, Row)> = by_title(load(w, &[Ai::Claude]), needle, r)
        .into_iter()
        .filter_map(|x| wrote(&x.path).filter(|t| *t < cut).map(|t| (t, x)))
        .collect();
    old.sort_by_key(|(t, _)| *t);
    if old.is_empty() {
        out::line(&format!("  no chats idle over {days} days"));
        return Err(0);
    }
    out::line("");
    for (t, x) in &old {
        let stamp = chatq_core::time::stamp_utc((*t).into());
        out::line(&out::clipped(
            &format!("  {:>4}  {}  {}", age(&stamp, w.fl), x.title, x.id8()),
            out::screen_width().saturating_sub(1) as i64,
        ));
    }
    if r.flag("WhatIf") {
        out::say("     -WhatIf: nothing changed", Colour::DarkGray);
        return Err(0);
    }
    if !r.flag("Force") {
        out::line("");
        if !ask::confirm(&format!("  Archive these {} chats?", old.len()), true) {
            out::line("nothing archived");
            return Err(1);
        }
    }
    Ok(old.into_iter().map(|(_, x)| x).collect())
}

pub fn remove(r: &Request) -> i32 {
    // -Archive is chatarchive now; Target takes the words left over, so the
    // old switch would land in the title searched for
    let old = |t: &String| {
        let low = t.to_lowercase();
        let name = low.split(':').next().unwrap_or("");
        name.len() >= 3 && "-archive".starts_with(name)
    };
    if targets(r).iter().any(old) {
        out::error(
            "chatrm has no -Archive any more - chatarchive <id>... | \"<title>\" puts a chat away",
        );
        return 1;
    }
    taking(r, false)
}

pub fn archive(r: &Request) -> i32 {
    taking(r, true)
}

/// The delete for the shell's other callers: one chat they found themselves.
pub fn forget(r: &Request) -> i32 {
    let Some(ai) = Ai::parse(r.text("Provider")) else {
        out::error("  chatq-cli: no such provider");
        return 64;
    };
    let path = PathBuf::from(r.text("Path"));
    let chat = Chat {
        ai,
        id: r.text("Id"),
        path: &path,
        title: r.text("Title"),
    };
    let w = world(r);
    // the delete by id has asked the windows before it calls
    let done = shell::delete(&w.env, &w.seams, &w.places, &chat, false, false);
    i32::from(!said(r.text("Title"), &done, "deleted "))
}

// ---------------------------------------------------------------- restore

fn thread_names(codex: &Path) -> HashMap<String, String> {
    let text = std::fs::read(codex.join("session_index.jsonl")).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .filter_map(|l| {
            let v: Value = serde_json::from_str(l).ok()?;
            Some((
                v.get("id")?.as_str()?.to_lowercase(),
                v.get("thread_name")?.as_str()?.to_string(),
            ))
        })
        .filter(|(_, n)| !n.is_empty())
        .collect()
}

fn archive_rows(w: &World) -> Vec<Archived> {
    let names = thread_names(&w.env.env.codex_home);
    putaway::archived(&w.env, &|id| names.get(&id.to_lowercase()).cloned())
}

pub fn restore(r: &Request) -> i32 {
    if targets(r).iter().any(|t| blank(t)) {
        out::error("usage: chatrestore [\"<title>\" | <id>]");
        return 0;
    }
    let w = world(r);
    let all = archive_rows(&w);
    let typed = targets(r).join(" ");
    let t = typed.trim().trim_matches(['\'', '"']).trim();
    if t.is_empty() {
        if all.is_empty() {
            out::say(
                "  nothing archived - chatarchive <title> puts a chat here",
                Colour::DarkGray,
            );
            return 0;
        }
        out::line("");
        for x in &all {
            out::say(
                &format!("  {:<7} {:>5}  {}", x.provider, age(&x.when, w.fl), x.title),
                Colour::Cyan,
            );
        }
        out::say("  chatrestore <title|id> brings one back", Colour::DarkGray);
        out::line("");
        return 0;
    }
    let low = t.to_lowercase();
    let pick =
        |f: &dyn Fn(&Archived) -> bool| -> Vec<&Archived> { all.iter().filter(|x| f(x)).collect() };
    let mut hits = if id_like(t) {
        pick(&|x| x.id.to_lowercase().starts_with(&low))
    } else {
        Vec::new()
    };
    if hits.is_empty() {
        hits = pick(&|x| x.title.to_lowercase() == low);
    }
    if hits.is_empty() {
        hits = pick(&|x| x.title.to_lowercase().contains(&low));
    }
    match hits.as_slice() {
        [] => {
            out::error(&format!(
                "  nothing archived is titled like '{t}' - chatrestore lists them"
            ));
            1
        }
        [one] => {
            let exe = codex_exe(&w);
            match putaway::restore(&w.env, &w.seams, exe.as_deref(), one) {
                Ok(note) => {
                    if let Some(n) = note {
                        out::error(&format!("  {n}"));
                    }
                    let ai = if ieq(&one.provider, "codex") {
                        Ai::Codex
                    } else {
                        Ai::Claude
                    };
                    load(&w, &[ai]);
                    out::say(&format!("  restored {}", one.title), Colour::Green);
                    out::say(
                        "  reload the VS Code window to see it in the chat list",
                        Colour::DarkGray,
                    );
                    0
                }
                Err(why) => {
                    say_kept(&one.title, &why);
                    1
                }
            }
        }
        many => {
            out::error(&format!(
                "  '{t}' matches {} archived chats - type more of the title, or its id:",
                many.len()
            ));
            for x in many {
                let id = x.id.get(..8).unwrap_or(&x.id);
                out::say(&format!("    {id}  {}", x.title), Colour::DarkGray);
            }
            1
        }
    }
}

// ---------------------------------------------------------------- ghosts

/// Claude chats a `claude -p` run hid from Claude Code's lists, listed again.
fn relist(w: &World, rows: &[Row]) {
    let Ok(live) = shell::registry(&w.env, &w.seams) else {
        return;
    };
    let mut held = Vec::new();
    for x in rows.iter().filter(|x| x.ai == Ai::Claude && !x.hidden) {
        match chatq_core::runlive::relist(&x.path, &x.id, &live, w.fl) {
            chatq_core::runlive::Listed::Relisted => out::say(
                &format!("  listed again in Claude Code: {}", x.title),
                Colour::Green,
            ),
            chatq_core::runlive::Listed::Held => held.push(x.title.clone()),
            _ => {}
        }
    }
    if !held.is_empty() {
        out::say(
            &format!(
                "  {} more left out of Claude Code's lists, in use now - chatclean again once idle: {}",
                held.len(),
                held.join(", ")
            ),
            Colour::DarkGray,
        );
    }
}

pub fn clean(r: &Request) -> i32 {
    let w = world(r);
    let ais = wanted(r);
    let rows = load(&w, &ais);
    if ais.contains(&Ai::Claude) {
        relist(&w, &rows);
    }
    let ghosts: Vec<Row> = rows
        .into_iter()
        .filter(|x| x.blank && still_blank(&w, x))
        .collect();
    if ghosts.is_empty() {
        out::line("no ghost chats found");
        return 0;
    }
    let chosen: Vec<Row> = if r.flag("Force") {
        ghosts
    } else {
        let title = format!("{} ghost chats (no messages at all)", ghosts.len());
        out::say(&format!("  {title}"), Colour::Cyan);
        let line = |i: usize| list_line(&ghosts[i], w.fl);
        let picked = match ask::picker() {
            Some(mut keys) => ask::many_of(&mut keys, ghosts.len(), &line),
            None => {
                for i in 0..ghosts.len() {
                    out::error(&format!("    {}", line(i)));
                }
                out::error(
                    "  delete which? not asked: no console to ask on, so none (-Force deletes all)",
                );
                Vec::new()
            }
        };
        picked.into_iter().map(|i| ghosts[i].clone()).collect()
    };
    if chosen.is_empty() {
        out::line("nothing deleted");
        return 1;
    }
    let took = take_all(&w, r, &chosen, false, true);
    out::line("");
    advise(&w, r, &took, "deleted", false);
    i32::from(took.failed)
}

// ---------------------------------------------------------------- Tab

/// (value, text, tip) rows of the archive's chats, for chatrestore.
pub fn archived_titles(r: &Request, word: &str) -> Vec<(String, String, String)> {
    let w = world(r);
    let word = word.trim_matches(['\'', '"']).to_lowercase();
    let quote = |t: &str| format!("'{}'", t.replace('\'', "''"));
    archive_rows(&w)
        .into_iter()
        .filter(|x| {
            x.title.to_lowercase().contains(&word) || x.id.to_lowercase().starts_with(&word)
        })
        .take(25)
        .map(|x| (quote(&x.title), x.title.clone(), x.provider))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ai: Ai, id: &str, path: &str) -> Row {
        Row {
            ai,
            id: id.into(),
            title: "t".into(),
            group: "app".into(),
            cwd: String::new(),
            path: path.into(),
            when: String::new(),
            size: 0,
            blank: false,
            hidden: false,
        }
    }

    #[test]
    fn a_part_of_an_id_is_found_where_each_ai_names_its_chats() {
        let id = "aaaaaaaa-1111-4222-8333-000000000001";
        let rows = [
            row(Ai::Claude, id, &format!("p/{id}.jsonl")),
            row(Ai::Claude, id, &format!("q/{id}.jsonl")),
            row(
                Ai::Antigravity,
                id,
                &format!("b/{id}/.system_generated/logs/transcript.jsonl"),
            ),
            row(Ai::Gemini, id, "chats/session-2026-aaaaaaaa.jsonl"),
            row(Ai::CopilotCli, "other", "s/other/events.jsonl"),
        ];
        let chats = by_id(&rows, "aaaaaaaa-11");
        let of: Vec<(&str, usize)> = chats.iter().map(|f| (f[0].ai.name(), f.len())).collect();
        assert_eq!(of, [("claude", 2), ("antigravity", 1), ("gemini", 1)]);
        assert!(id_like("aaaaaa") && id_like(id) && !id_like("aaaaa") && !id_like("decade-z"));
    }

    #[test]
    fn a_chat_of_a_sibling_folder_is_not_this_projects() {
        let mut x = row(Ai::Claude, "i", "p/i.jsonl");
        x.group = "D--src-app-Mobile".into();
        assert!(!in_project(&x, "D:\\src\\app", Flavour::Core));
        x.group = "D--src-app".into();
        assert!(in_project(&x, "D:\\src\\app\\", Flavour::Core));
        let mut y = row(Ai::Codex, "i", "r.jsonl");
        y.cwd = "D:\\b\\app".into();
        assert!(!in_project(&y, "D:\\a\\app", Flavour::Core));
    }

    /// A world over a scratch folder: its bin is a folder there.
    fn scratch(name: &str) -> (PathBuf, World) {
        let dir = std::env::current_exe()
            .expect("exe")
            .with_file_name(format!("chats-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).expect("scratch");
        let mut env = RemoveEnv::new(
            &dir.join("data"),
            dir.join("claude"),
            Flavour::Core,
            Zone::Local,
        );
        env.env.codex_home = dir.join("codex");
        env.env.copilot_home = dir.join("copilot");
        env.env.user_home = dir.clone();
        env.close_wait = Duration::from_millis(50);
        env.close_poll = Duration::from_millis(10);
        let mut seams = RemoveSeams::real();
        let bin = dir.join("bin");
        seams.bin = Arc::new(move |p: &Path, _: &[&Path]| {
            std::fs::rename(p, bin.join(p.file_name().expect("name")))
        });
        seams.keep = seams.bin.clone();
        seams.takes = Arc::new(|_| true);
        seams.procs = Arc::new(|| Some(Vec::new()));
        let w = World {
            env,
            seams,
            places: Places {
                gemini: dir.join("gemini"),
                code_user: dir.join("code"),
                agy: None,
            },
            homes: index::Homes {
                claude: dir.join("claude"),
                codex: dir.join("codex"),
                gemini: dir.join("gemini"),
                copilot: dir.join("copilot"),
                code_user: dir.join("code"),
            },
            data: dir.join("data"),
            fl: Flavour::Core,
        };
        (dir, w)
    }

    #[test]
    fn chatclean_asks_again_before_each_take() {
        let (dir, w) = scratch("ghost");
        let id = "aaaaaaaa-1111-4222-8333-000000000001";
        let chat = dir.join(format!("claude/projects/p/{id}.jsonl"));
        std::fs::create_dir_all(chat.parent().expect("dir")).expect("dir");
        // listed as a ghost, and written to since
        std::fs::write(
            &chat,
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
        )
        .expect("chat");
        let r = crate::req::parse(
            "{\"v\":1,\"cmd\":\"chatclean\",\"args\":{},\"root\":\"r\"}",
            false,
        )
        .unwrap_or_else(|_| panic!("request"));
        let ghost = row(Ai::Claude, id, &chat.to_string_lossy());
        let took = take_all(&w, &r, &[ghost], false, true);
        assert!(chat.exists());
        assert!(took.n == 0 && took.failed);
    }

    #[test]
    fn a_chat_deleted_in_part_fails_the_run() {
        let mut took = Took::default();
        let done = Done {
            taken: chatq_overlay_collect::remove::take::Taken {
                gone: true,
                partly: true,
                ..Default::default()
            },
            ..Default::default()
        };
        took.add(&row(Ai::Codex, "i", "r.jsonl"), done, "deleted ");
        assert!(took.n == 1 && took.failed);
    }
}
