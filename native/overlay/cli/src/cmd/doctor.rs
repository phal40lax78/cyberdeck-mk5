//! chatdoctor: every check but the two the shell makes itself, the profile
//! line and whether this program starts, which it hands over in `ProfileLine`
//! and `CliLine` ([chatdoctor](src/discoverability.ps1)). It only looks: no
//! network, nothing started, no CLI run, and no key, topic, token, relay or
//! command is printed.

use crate::cmd::{qlist, queue::Ctx};
use crate::out::{self, Colour};
use crate::req::{self, Request};
use crate::words::overlay;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::live::index::index_rows;
use chatq_core::live::procs;
use chatq_core::live::registry::{RegistryCache, is_session_alive, read_registry, registry_dir};
use chatq_core::live::types::Proc;
use chatq_core::{clifind, fsx, launch, pushconf, replyconfig};
use chatq_overlay_collect::notes;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tag {
    Ok,
    Warn,
    Fail,
}

struct Finding {
    tag: Tag,
    text: String,
    hint: String,
}

#[derive(Default)]
struct Findings(Vec<Finding>);

impl Findings {
    fn add(&mut self, tag: Tag, text: impl Into<String>, hint: impl Into<String>) {
        self.0.push(Finding {
            tag,
            text: text.into(),
            hint: hint.into(),
        });
    }

    fn ok(&mut self, text: impl Into<String>) {
        self.add(Tag::Ok, text, "");
    }

    /// A check the shell made: its tag, text and hint.
    fn given(&mut self, line: &[&str]) {
        let [tag, text, rest @ ..] = line else { return };
        let tag = match *tag {
            "ok" => Tag::Ok,
            "warn" => Tag::Warn,
            _ => Tag::Fail,
        };
        self.add(tag, *text, rest.first().copied().unwrap_or(""));
    }
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn watcher(c: &Ctx, queued: usize, out: &mut Findings) {
    if c.alive() {
        out.ok("a watcher is running");
    } else if queued > 0 {
        out.add(
            Tag::Warn,
            format!(
                "no watcher is running, and {queued} queued job{} wait for one",
                s(queued)
            ),
            "chatqrun",
        );
    } else {
        out.ok("no watcher running (it starts when something is queued)");
    }
}

fn native_watcher(c: &Ctx, version: &str, out: &mut Findings) {
    let env = std::env::var("CHATQ_CHATQD").ok();
    let bin = launch::binary_path(&c.p, version, env.as_deref());
    if launch::fuse_blown(&c.p, version, c.now) {
        out.add(
            Tag::Warn,
            format!("chatqd failed 3 times for {version}, so nothing is sent until it runs"),
            "delete data/native/fuse.json to let chatqd try again",
        );
    } else if launch::runnable(&bin) {
        out.ok(format!("chatqd for {version} is there"));
    } else {
        out.add(
            Tag::Warn,
            format!("no chatqd for {version} here, so nothing queued is sent"),
            "install or update the VS Code extension, or run the installer again",
        );
    }
}

fn panel(c: &Ctx, version: &str, out: &mut Findings) {
    let auto = overlay::auto_start_on(&c.p);
    if cfg!(windows) && !launch::overlay_path(&c.p, version).is_file() {
        let text = format!("no chatq-overlay.exe for {version}");
        if auto {
            let fix = overlay::missing(&c.p, version).1;
            out.add(Tag::Warn, format!("{text}, so there is no overlay"), fix);
        } else {
            out.ok(format!("{text} (auto-start is off)"));
        }
    } else if overlay::alive(&c.p) {
        out.ok("the overlay is running");
    } else if auto {
        out.add(Tag::Warn, "the overlay is not running", "cyberdeck");
    } else {
        out.ok("the overlay is not running (auto-start is off)");
    }
}

/// A live chat whose status word this version does not know.
fn status_words(c: &Ctx, out: &mut Findings) {
    let sessions = registry_dir(&c.env.claude_home.to_string_lossy(), Path::new(""));
    let entries = match read_registry(&sessions, &mut RegistryCache::default(), c.fl) {
        Ok(e) => e,
        Err(why) => {
            out.add(
                Tag::Warn,
                format!("could not check what the chats say they do - {why}"),
                "",
            );
            return;
        }
    };
    let odd: Vec<_> = entries
        .into_iter()
        .filter(|e| !e.status_word.is_empty())
        .collect();
    if odd.is_empty() {
        return;
    }
    // under the tests' root the processes are those its procs.json lists
    let listed = std::env::var_os(req::TEST_ROOT)
        .filter(|v| !v.is_empty())
        .and_then(|root| std::fs::read(PathBuf::from(root).join("procs.json")).ok());
    let list = match listed {
        Some(text) => serde_json::from_slice(&text).ok(),
        None => crate::words::processes(procs::table),
    };
    let Some(list) = list else {
        return;
    };
    let table: HashMap<u32, Proc> = list.into_iter().map(|p| (p.pid, p)).collect();
    let machine = chatq_overlay_collect::sys::machine_name();
    let live: Vec<Value> = odd
        .iter()
        .filter(|e| is_session_alive(e, &table, c.zone, None, &machine, c.fl))
        .map(|e| serde_json::json!({ "word": e.status_word, "version": e.version }))
        .collect();
    if live.is_empty() {
        return;
    }
    let said = notes::state_text(&live.iter().collect::<Vec<_>>());
    let (head, rest) = said.split_once('\n').unwrap_or((&said, ""));
    out.add(Tag::Warn, head, rest);
}

/// What the overlay last wrote of the providers' status pages: its
/// data/overlay.json is read, nothing asked ([Get-ChatqServiceStatus]).
fn service(c: &Ctx, out: &mut Findings) {
    const LOG: &str =
        "data/logs/overlay.log says why; cyberdeck -ServiceStatus off stops the asking";
    let not_watched =
        "service status: not watched here (no overlay runs, or this one does not check)";
    let snap = overlay::alive(&c.p)
        .then(|| fsx::read_json(&c.p.overlay(), c.fl))
        .flatten();
    let svc = get(get(snap.as_ref(), "header"), "service");
    let Some(svc) = svc.filter(|v| v.as_object().is_some_and(|m| !m.is_empty())) else {
        out.ok(not_watched);
        return;
    };
    if get(Some(svc), "on").and_then(Value::as_bool) == Some(false) {
        out.ok("service status: off (cyberdeck -ServiceStatus on turns it on)");
        return;
    }
    let now = c.now.timestamp_millis();
    let ms = |v: Option<&Value>| {
        v.and_then(Value::as_f64)
            .map(|n| n.round_ties_even() as i64)
    };
    let checked = ms(get(Some(svc), "checkedAt"));
    let why = to_ps_string(get(Some(svc), "why"));
    if !qlist::fresh_reading(svc, now) {
        let old = checked.is_some_and(|at| now - at > 600_000);
        if !why.is_empty() {
            out.add(
                Tag::Warn,
                format!("service status: could not be read - {why}"),
                LOG,
            );
        } else if old {
            out.add(
                Tag::Warn,
                "service status: could not be read - the last reading is over 10 minutes old",
                LOG,
            );
        } else {
            out.ok("service status: not read yet (the overlay asks about every 2 minutes)");
        }
        return;
    }
    let incidents = qlist::incidents(c, svc);
    if incidents.is_empty() {
        // a fresh reading of one page and a failed other: not "all"
        if why.is_empty() {
            let at = checked
                .and_then(chatq_core::time::Instant::from_timestamp_millis)
                .map(|t| format!(", checked {}", c.culture().hh_mm(&c.zone.wall(t))))
                .unwrap_or_default();
            out.ok(format!("service status: all operational{at}"));
        } else {
            out.add(
                Tag::Warn,
                format!("service status: all operational for what was read, but {why}"),
                LOG,
            );
        }
        return;
    }
    for (line, link, colour) in incidents {
        let text = format!("service status: {line}");
        // a maintenance is nothing wrong
        if matches!(colour, Colour::DarkGray) {
            out.ok(text);
        } else if link.is_empty() {
            out.add(
                Tag::Warn,
                text,
                "cyberdeck -ServiceStatus off stops the asking",
            );
        } else {
            out.add(Tag::Warn, text, link);
        }
    }
}

/// Only found, not run: asked its version, a CLI that hangs would hang this.
fn clis(c: &Ctx, user_home: &Path, out: &mut Findings) {
    let env = clifind::Env::process(user_home, &c.env.claude_home);
    for (provider, name, var, none, fix) in [
        ("claude", "claude", "CHATQ_CLAUDE", "", "PATH"),
        ("codex", "codex", "CHATQ_CODEX", "Codex", "PATH"),
        (
            "antigravity",
            "agy",
            "CHATQ_ANTIGRAVITY",
            "Antigravity",
            "agy installed",
        ),
        (
            "copilotcli",
            "copilot",
            "CHATQ_COPILOTCLI",
            "Copilot CLI",
            "PATH",
        ),
    ] {
        match clifind::exe_pick(provider, &env) {
            None if none.is_empty() => out.add(
                Tag::Fail,
                "no claude CLI found",
                "install Claude Code, or set CHATQ_CLAUDE to its path",
            ),
            None => out.ok(format!("no {name} CLI (only needed for {none} chats)")),
            Some(p) if !Path::new(&p.path).exists() => {
                let used = match fix {
                    "PATH" => "one on PATH",
                    _ => "one agy installed",
                };
                out.add(
                    Tag::Fail,
                    format!(
                        "{} points at a {name} that is not there: {}",
                        p.from, p.path
                    ),
                    format!("fix {var}, or remove it to use the {used}"),
                );
            }
            Some(p) => out.ok(format!("{name} found ({}): {}", p.from, p.path)),
        }
    }
}

/// The file's presence only: reading it would open the token.
fn login(c: &Ctx, out: &mut Findings) {
    if c.env.claude_home.join(".credentials.json").exists() {
        out.ok("a Claude login is saved");
    } else if cfg!(target_os = "macos") {
        out.ok("the Claude login is in the keychain (not checked)");
    } else {
        out.add(
            Tag::Warn,
            "no saved Claude login, so live usage and queued runs cannot sign in",
            "run claude once and log in",
        );
    }
}

fn phone(c: &Ctx, out: &mut Findings) {
    let cfg = chatq_core::config::read_config(&c.p.config(), c.fl);
    let has = |k: &str| truthy(get(Some(&cfg), k));
    let set = has("join")
        || has("ntfy")
        || pushconf::ready(&cfg)
        || chatq_core::permitrun::command_links(&cfg);
    let rc = replyconfig::read(&cfg, c.now, c.fl);
    let yn = |b: bool| if b { "yes" } else { "no" };
    let say = format!(
        "phone: a channel is set {}, paired {}",
        yn(set),
        yn(rc.paired)
    );
    // replies off (reply.on false, or never chosen) is alerts only, a choice:
    // unpaired is a fault only when replies are wanted
    if set && rc.wanted && !rc.paired {
        out.add(
            Tag::Warn,
            format!("{say} - a tap on an alert opens nothing"),
            "chatnotify -Pair",
        );
    } else if !set {
        out.ok(format!("{say} (optional: chatnotify -Setup)"));
    } else if !rc.wanted {
        out.ok(format!("{say} (replies off)"));
    } else {
        out.ok(say);
    }
}

fn data_writable(c: &Ctx, out: &mut Findings) {
    let data = PathBuf::from(&c.p.data);
    let probe = data.join(format!("doctor-{}.tmp", std::process::id()));
    let wrote = std::fs::create_dir_all(&data).and_then(|()| std::fs::write(&probe, "x"));
    let _ = std::fs::remove_file(&probe);
    match wrote {
        Ok(()) => out.ok(format!("data/ is writable ({})", c.p.data)),
        Err(_) => out.add(
            Tag::Fail,
            format!("cannot write to {}", c.p.data),
            "give your user write access to that folder",
        ),
    }
}

fn chat_index(c: &Ctx, out: &mut Findings) {
    let file = Path::new(&c.p.data).join("chat-index.csv");
    let Ok(meta) = std::fs::metadata(&file) else {
        out.add(
            Tag::Warn,
            "no chat index, so Tab has nothing to complete from",
            "chatindex",
        );
        return;
    };
    let n = index_rows(&c.p, c.fl).len();
    let hours = meta
        .modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map_or(0, |d| (d.as_secs_f64() / 3600.0).round_ties_even() as i64);
    let age = if hours < 48 {
        format!("{hours} h")
    } else {
        format!("{} days", (hours as f64 / 24.0).round_ties_even() as i64)
    };
    if n > 0 {
        out.ok(format!("chat index has {n} chat{}, built {age} ago", s(n)));
    } else {
        out.add(Tag::Warn, "the chat index is empty", "chatindex");
    }
}

/// The VS Code extension's installed versions: every editor's extensions
/// folder, none VS Code has uninstalled or is deleting
/// ([Get-ChatExtensionInstalled]).
fn extension_versions(home: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for root in [".vscode", ".vscode-insiders", ".cursor", ".windsurf"] {
        let ext = home.join(root).join("extensions");
        let gone = std::fs::read_to_string(ext.join(".obsolete"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        for e in std::fs::read_dir(&ext).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let Some(rest) = [
                "redaechan.chat-session-agent-mk5-",
                "redaechan.charlie-and-the-chat-factory-",
            ]
            .iter()
            .find_map(|id| lower.strip_prefix(id)) else {
                continue;
            };
            let uninstalled = gone.get(&name).and_then(Value::as_bool) == Some(true);
            if lower.ends_with(".vsctmp") || uninstalled || !e.path().is_dir() {
                continue;
            }
            let version = rest.split('-').next().unwrap_or("");
            let numbers: Vec<&str> = version.split('.').collect();
            if numbers.len() == 3 && numbers.iter().all(|n| n.parse::<u32>().is_ok()) {
                all.push(version.to_string());
            }
        }
    }
    all
}

fn extension(version: &str, home: &Path, out: &mut Findings) {
    let newest = extension_versions(home)
        .into_iter()
        .filter_map(|v| clifind::parse_version(&v).map(|p| (p, v)))
        .max_by(|a, b| clifind::cmp_version(&a.0, &b.0));
    let Some((_, newest)) = newest else { return };
    if ieq(&newest, version) {
        out.ok(format!(
            "the VS Code extension is {newest}, the same as these scripts"
        ));
    } else {
        out.add(
            Tag::Warn,
            format!("the VS Code extension is {newest} but these scripts are {version}"),
            "reload VS Code, or run chatinstall from the newer copy",
        );
    }
}

fn check(c: &mut Ctx, r: &Request, user_home: &Path) -> Vec<Finding> {
    let mut out = Findings::default();
    let jobs = c.jobs();
    let count = |state: &str| {
        jobs.iter()
            .filter(|j| ieq(&to_ps_string(get(Some(j), "state")), state))
            .count()
    };
    let queued = count("queued");
    let version =
        launch::read_loader_version(&Path::new(&c.p.root).join("Chat-Session-Agent-Mk5.ps1"))
            .unwrap_or_else(|| r.loader.clone());
    out.given(&r.list("ProfileLine"));
    watcher(c, queued, &mut out);
    native_watcher(c, &version, &mut out);
    out.given(&r.list("CliLine"));
    panel(c, &version, &mut out);
    status_words(c, &mut out);
    service(c, &mut out);
    clis(c, user_home, &mut out);
    login(c, &mut out);
    phone(c, &mut out);
    data_writable(c, &mut out);
    chat_index(c, &mut out);
    let failed = count("failed");
    let say = format!(
        "queue: {queued} queued, {} running, {failed} failed",
        count("running")
    );
    if failed > 0 {
        out.add(
            Tag::Warn,
            say,
            "chatqlist, then chatqlog <n> for why, chatqrun <n> to try again",
        );
    } else {
        out.ok(say);
    }
    extension(&r.loader, user_home, &mut out);
    out.0
}

pub fn run(r: &Request) -> i32 {
    let mut c = Ctx::new(r);
    let mut home = c.env.user_home.clone();
    // under the test variable, no store of the user's own is read
    if let Some(base) = req::test_root() {
        let codex = c.env.codex_home.to_string_lossy().into_owned();
        if let Some(why) = req::outside(&[&codex]) {
            out::error(&format!("chatq-cli test guard: {why}"));
            return 1;
        }
        home = PathBuf::from(base);
    }
    let found = check(&mut c, r, &home);
    out::line("");
    for f in &found {
        let (word, colour) = match f.tag {
            Tag::Ok => ("ok  ", Colour::Green),
            Tag::Warn => ("warn", Colour::Yellow),
            Tag::Fail => ("fail", Colour::Red),
        };
        out::part(&format!("  {word} "), colour);
        out::line(&f.text);
        if !f.hint.is_empty() {
            out::say(&format!("    -> {}", f.hint), Colour::DarkGray);
        }
    }
    let n = |tag| found.iter().filter(|f| f.tag == tag).count();
    out::line("");
    out::line(&format!(
        "  {} ok, {} warn, {} fail",
        n(Tag::Ok),
        n(Tag::Warn),
        n(Tag::Fail)
    ));
    out::line("");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_asked_three_minutes_ago_with_nothing_to_show_is_not_read_yet() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap().join("tmp").join("doctor-status");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        let c = Ctx::new(&Request {
            cmd: "chatdoctor".into(),
            args: Default::default(),
            cwd: root.display().to_string(),
            loader: "1.0.0".into(),
            root: root.display().to_string(),
            claude: root.join("claude").display().to_string(),
            core: true,
        });
        let asked = c.now.timestamp_millis() - 180_000;
        let snap = serde_json::json!({"header": {"service":
            {"on": true, "checkedAt": asked, "providers": []}}});
        std::fs::write(c.p.overlay(), snap.to_string()).unwrap();
        let _overlay = fsx::try_lock(&root.join("data").join("overlay.lock")).unwrap();
        let mut out = Findings::default();
        service(&c, &mut out);
        assert_eq!(out.0.len(), 1);
        assert_eq!(out.0[0].tag, Tag::Ok);
        assert!(out.0[0].text.starts_with("service status: not read yet"));
    }

    #[test]
    fn the_shells_lines_and_the_installed_extensions() {
        let mut out = Findings::default();
        out.given(&["warn", "no line", "chatinstall"]);
        out.given(&["ok", "there"]);
        out.given(&[]);
        assert_eq!(out.0.len(), 2);
        assert_eq!(out.0[0].tag, Tag::Warn);
        assert_eq!(out.0[0].hint, "chatinstall");

        let base = std::env::temp_dir().join(format!("chatq-doctor-ext-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ext = base.join(".vscode/extensions");
        for d in [
            "redaechan.chat-session-agent-mk5-1.2.3",
            "redaechan.chat-session-agent-mk5-1.10.0-win32-x64",
            "redaechan.chat-session-agent-mk5-9.0.0",
            "redaechan.chat-session-agent-mk5-9.9.9.vsctmp",
            "someone.else-10.0.0",
        ] {
            std::fs::create_dir_all(ext.join(d)).unwrap();
        }
        std::fs::write(
            ext.join(".obsolete"),
            r#"{"redaechan.chat-session-agent-mk5-9.0.0":true}"#,
        )
        .unwrap();
        let mut said = Findings::default();
        extension("1.10.0", &base, &mut said);
        assert_eq!(said.0[0].tag, Tag::Ok, "{}", said.0[0].text);
        let _ = std::fs::remove_dir_all(&base);
    }
}
