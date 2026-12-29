//! chatqlist: the queue written out, `-Worktrees` chatq's worktrees and
//! `-Board` data/queue.md opened. `chatq` with no chat named shows the same
//! list.

use crate::cmd::{qrm, queue::Ctx};
use crate::out::{self, Colour, cell, cells, clipped};
use crate::req::{self, Request};
use chatq_core::answered;
use chatq_core::autoscan::{conf, marks, state};
use chatq_core::board;
use chatq_core::jobs::{is_continue, state_in};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::time::{Instant, date_of_in};
use chatq_core::worktree::{self, SysGit};
use chatq_core::{attach, fsx, reserve, spare};
use chatq_overlay_collect::cutoff;
use chatq_overlay_collect::types::{CiMap, CiSet, CutOff};
use chatq_overlay_collect::words::chat_age_at;
use chatq_send::footer::Footer;
use chrono::Duration;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A line's pieces, each in its colour.
type Line = Vec<(String, Colour)>;

const DOT: &str = "\u{00B7}";

pub fn run(r: &Request) -> i32 {
    let mut c = Ctx::new(r);
    // under the test variable, no store of the user's own is read
    if let Some(base) = req::test_root() {
        let config = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
        let codex = c.env.codex_home.to_string_lossy().into_owned();
        if let Some(why) = req::outside(&[&config, &codex]) {
            out::error(&format!("chatq-cli test guard: {why}"));
            return 1;
        }
        c.env.user_home = PathBuf::from(base);
    }
    if r.flag("Worktrees") {
        print(&worktrees(&c));
        return 0;
    }
    if r.flag("Board") {
        return open_board(&c);
    }
    let width = r.args.get("Width").and_then(Value::as_i64).unwrap_or(0);
    let width = if width < 40 { 100 } else { width };
    let config = std::env::var("CLAUDE_CONFIG_DIR").ok();
    let codex = std::env::var("CODEX_HOME").ok();
    let homes = Homes {
        config: config.as_deref(),
        codex: codex.as_deref(),
    };
    print(&list(&c, r.flag("All"), width, &homes));
    0
}

fn print(lines: &[Line]) {
    for line in lines {
        match line.split_last() {
            None => out::line(""),
            Some(((last, colour), before)) => {
                for (text, colour) in before {
                    out::part(text, *colour);
                }
                out::say(last, *colour);
            }
        }
    }
}

fn one(text: impl Into<String>, colour: Colour) -> Line {
    vec![(text.into(), colour)]
}

/// `"$($j.<name>)"`
fn text(v: &Value, name: &str) -> String {
    to_ps_string(get(Some(v), name))
}

fn date(c: &Ctx, v: &Value, name: &str) -> Option<Instant> {
    date_of_in(get(Some(v), name), c.fl, c.zone)
}

fn held(c: &Ctx, name: &str) -> bool {
    fsx::lock_held(&Path::new(&c.p.data).join(name))
}

/// `$env:CLAUDE_CONFIG_DIR` and `$env:CODEX_HOME`, where the usage is read.
struct Homes<'a> {
    config: Option<&'a str>,
    codex: Option<&'a str>,
}

fn list(c: &Ctx, all: bool, width: i64, homes: &Homes) -> Vec<Line> {
    let mut jobs = c.jobs();
    // a job waiting on you in a chat you went on in yourself: skipped, as the
    // overlay would, so the list does not call it waiting
    if answered::close_answered(&c.p, &jobs, c.fl, c.zone, c.now) {
        jobs = c.jobs();
    }
    let blocks = c.blocks();
    let queued: Vec<Value> = jobs
        .iter()
        .filter(|j| state_in(j, &["queued"]))
        .cloned()
        .collect();
    let eta = board::eta(
        &jobs,
        &blocks,
        &reserve::holds(&c.p, &queued, c.now, c.fl),
        &spare::holds(&c.p, &queued, c.now, c.fl),
        c.slots(),
        c.now,
        c.fl,
        c.zone,
        c.culture(),
    );
    let mut out: Vec<Line> = vec![Vec::new()];
    let mut status =
        board::status_line(&jobs, &blocks, c.now, c.fl, c.zone, c.culture(), c.slots());
    // the board's is written by a running watcher alone
    if !c.alive()
        && let Some(before) = status.strip_suffix("watcher running")
    {
        status = format!("{before}watcher stopped");
    }
    out.push(one(format!(" {status}"), Colour::DarkGray));
    let footer = Footer {
        paths: &c.p,
        user_home: &c.env.user_home,
        claude_config_dir: homes.config,
        codex_home: homes.codex,
        now: c.now,
        zone: c.zone,
        fl: c.fl,
        culture: c.culture(),
    };
    if let Some(usage) = footer.list_usage(&blocks) {
        out.push(one(format!("  usage  {usage}"), Colour::DarkGray));
    }
    service(c, &mut out);
    let cut = cut_off(c, &jobs);
    auto_line(c, &jobs, &cut, &mut out);
    open_jobs(c, &jobs, &eta, width, &mut out);
    if !cut.is_empty() {
        cut_lines(c, &jobs, &cut, &mut out);
    }
    done_jobs(c, &jobs, all, width, &mut out);
    out.push(one(
        format!(
            "  chatq <n> opens prompt n {DOT} chatqlist -Board = live board in VS Code {DOT} chatqlog <n> = what a run did"
        ),
        Colour::DarkGray,
    ));
    out.push(Vec::new());
    out
}

/// The service incidents, as the overlay host last wrote them: none where no
/// overlay runs.
fn service(c: &Ctx, out: &mut Vec<Line>) {
    if !held(c, "overlay.lock") {
        return;
    }
    let Some(snap) = fsx::read_json(&c.p.overlay(), c.fl) else {
        return;
    };
    let Some(svc) = get(get(Some(&snap), "header"), "service") else {
        return;
    };
    if get(Some(svc), "on").and_then(Value::as_bool) == Some(false) {
        return;
    }
    for (mut line, link, colour) in incidents(c, svc) {
        if !link.is_empty() {
            line += &format!(" {DOT} {link}");
        }
        out.push(one(format!("  status  {line}"), colour));
    }
}

fn millis(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_f64)
        .map(|n| n.round_ties_even() as i64)
}

fn providers(svc: &Value) -> Vec<&Value> {
    match get(Some(svc), "providers") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

/// service.rs fresh(): not from the future, not over 600 s
fn fresh(p: &Value, now: i64) -> bool {
    millis(get(Some(p), "at")).is_some_and(|at| at <= now && now - at <= 600_000)
}

/// Whether any provider's reading in header.service still counts.
pub(crate) fn fresh_reading(svc: &Value, now: i64) -> bool {
    providers(svc).into_iter().any(|p| fresh(p, now))
}

/// Of the fresh readings, one (line, link, colour) per provider not
/// operational; a maintenance is dark gray.
pub(crate) fn incidents(c: &Ctx, svc: &Value) -> Vec<(String, String, Colour)> {
    let now = c.now.timestamp_millis();
    let mut all = Vec::new();
    for p in providers(svc).into_iter().filter(|p| fresh(p, now)) {
        let word = text(p, "status");
        let colour = match word.to_ascii_lowercase().as_str() {
            "major_outage" => Colour::Red,
            "under_maintenance" => Colour::DarkGray,
            "degraded_performance" | "partial_outage" => Colour::Yellow,
            _ => continue,
        };
        let incidents = match get(Some(p), "incidents") {
            Some(Value::Array(a)) => a.iter().collect(),
            Some(v) => vec![v],
            None => Vec::new(),
        };
        let incident = incidents
            .into_iter()
            .find(|i| truthy(Some(i)) && !text(i, "name").is_empty());
        let link = incident
            .map(|i| text(i, "link"))
            .filter(|l| l.to_ascii_lowercase().starts_with("https://"))
            .unwrap_or_else(|| text(p, "page"));
        let name = ["label", "worst", "provider"]
            .iter()
            .map(|k| text(p, k))
            .find(|n| !n.is_empty())
            .unwrap_or_default();
        let mut line = format!("{name}: {}", word.replace('_', " "));
        if let Some(i) = incident {
            line += &format!(" - {}", text(i, "name"));
            if let Some(since) =
                millis(get(Some(i), "since")).and_then(Instant::from_timestamp_millis)
            {
                line += &format!(" (since {})", c.culture().hh_mm(&c.zone.wall(since)));
            }
        }
        all.push((line, link, colour));
    }
    all
}

/// The chats the limit or a 529 cut off that nothing is queued for.
fn cut_off(c: &Ctx, jobs: &[Value]) -> Vec<CutOff> {
    let mut skip = CiSet::new();
    for j in jobs.iter().filter(|j| state_in(j, &["queued", "running"])) {
        let sid = text(j, "sessionId");
        if !sid.is_empty() {
            skip.insert(sid, ());
        }
    }
    let wall = c.zone.wall(c.now);
    let mut reads = 0;
    cutoff::scan(&c.env, wall, 12, &skip, &mut CiMap::new(), &mut reads).unwrap_or_else(|why| {
        out::error(&format!("  the cut-off chats could not be read: {why}"));
        Vec::new()
    })
}

/// The auto-continue line.
fn auto_line(c: &Ctx, jobs: &[Value], cut: &[CutOff], out: &mut Vec<Line>) {
    let Ok(cfg) = conf::read_auto(&c.p.config(), &c.p.auto_state(), c.fl, c.zone) else {
        return;
    };
    let queued = jobs
        .iter()
        .filter(|j| state_in(j, &["queued"]) && truthy(get(Some(j), "auto")))
        .count();
    let set = |word: &str| cfg.chats.values().filter(|p| ieq(&p.auto, word)).count();
    let (never, always) = (set("never"), set("always"));
    let off = cfg.mode == "off";
    if !(off || !cut.is_empty() || queued > 0 || never > 0 || always > 0) {
        return;
    }
    if off {
        let mut t = format!("  auto-continue off {DOT} chatq -AutoContinue ask|on turns it on");
        if always > 0 {
            t += &format!(" {DOT} {always} always");
        }
        out.push(one(t, Colour::DarkGray));
        return;
    }
    let overlay = held(c, "overlay.lock");
    if cfg.mode == "ask" && !overlay && !cut.is_empty() {
        out.push(one(
            "  auto-continue ask - but no overlay runs to ask about cut-off chats: cyberdeck starts it",
            Colour::Yellow,
        ));
        return;
    }
    if cfg.on && !(overlay || c.alive()) {
        out.push(one(
            "  auto-continue on - but nothing is watching for cut-off chats: cyberdeck starts the overlay",
            Colour::Yellow,
        ));
        return;
    }
    let mut bits = vec![format!("auto-continue {}", cfg.mode)];
    if queued > 0 {
        bits.push(format!("{queued} queued"));
    }
    if never > 0 {
        let s = if never == 1 { "" } else { "s" };
        bits.push(format!("{never} chat{s} never"));
    }
    if always > 0 {
        bits.push(format!("{always} always"));
    }
    out.push(one(
        format!("  {}", bits.join(&format!(" {DOT} "))),
        Colour::DarkGray,
    ));
}

fn open_jobs(c: &Ctx, jobs: &[Value], eta: &[(String, String)], width: i64, out: &mut Vec<Line>) {
    let open: Vec<&Value> = jobs
        .iter()
        .filter(|j| state_in(j, &["queued", "running", "needs-input", "failed"]))
        .collect();
    if open.is_empty() {
        out.push(one("  nothing queued", Colour::DarkGray));
        return;
    }
    let (send_w, num_w) = (16, 4);
    let rest = (width - num_w - send_w - 6).max(30);
    let chat_w = (rest as f64 * 0.42).round_ties_even() as usize;
    let prompt_w = rest as usize - chat_w;
    let num_w = num_w as usize;
    out.push(one(
        format!(
            "  {}{} {} sends",
            cell("#", num_w),
            cell("chat", chat_w),
            cell("prompt", prompt_w)
        ),
        Colour::DarkGray,
    ));
    let wall = c.zone.wall(c.now);
    for j in open {
        let prompt = if is_continue(get(Some(j), "kind")) {
            let auto = truthy(get(Some(j), "auto"));
            if auto { "continue (auto)" } else { "continue" }.to_string()
        } else {
            board::read_prompt(&c.p.queue, j)
                .ok()
                .flatten()
                .unwrap_or_default()
        };
        let stats = board::prompt_stats(&prompt);
        let lines = prompt.split('\n').count();
        let age = date(c, j, "chatWhen").map_or_else(String::new, |w| {
            format!(" ({})", chat_age_at(c.zone.wall(w), wall))
        });
        let (mut state, colour) = if state_in(j, &["queued"]) {
            let id = text(j, "id");
            let when = eta.iter().find(|(k, _)| ieq(k, &id));
            (
                when.map(|(_, v)| v.clone()).unwrap_or_default(),
                Colour::Gray,
            )
        } else if state_in(j, &["running"]) {
            let age = date(c, j, "startedAt")
                .map_or_else(|| "now".to_string(), |s| chat_age_at(c.zone.wall(s), wall));
            let state = if age == "now" {
                "running".to_string()
            } else {
                format!("running {age}")
            };
            (state, Colour::Green)
        } else if state_in(j, &["needs-input"]) {
            ("needs you".to_string(), Colour::Yellow)
        } else {
            ("failed".to_string(), Colour::Red)
        };
        // a run waiting on the phone to allow a call
        if state_in(j, &["running"]) {
            state += &board::permit_wait_text(j, c.now, c.fl, c.zone, c.culture());
        }
        out.push(vec![
            (format!("  {}", cell(&text(j, "seq"), num_w)), Colour::Plain),
            (
                format!("{} ", cell(&format!("{}{age}", text(j, "title")), chat_w)),
                Colour::Cyan,
            ),
            (format!("{} ", cell(&stats.first, prompt_w)), Colour::Plain),
            (state, colour),
        ]);
        let pad = " ".repeat(2 + num_w + chat_w + 1);
        let long = lines > 1 || cells(&stats.first) > prompt_w;
        let files = attach::list_for(&c.p, &text(j, "id")).len();
        let every = text(j, "every");
        let worktree = get(Some(j), "worktree").filter(|w| truthy(Some(*w)));
        let mut bits = Vec::new();
        if long {
            let chars = c.culture().n0(stats.chars as u64);
            bits.push(format!("{chars} chars {DOT} {lines} lines"));
        }
        if files > 0 {
            let s = if files == 1 { "" } else { "s" };
            bits.push(format!("+{files} file{s}"));
        }
        if !every.is_empty() {
            let digit = every.starts_with(|ch: char| ch.is_ascii_digit());
            let word = if digit { "every " } else { "" };
            bits.push(format!("repeats {word}{every}"));
        }
        if let Some(w) = worktree {
            let branch = text(w, "branch");
            bits.push(if branch.is_empty() {
                "in a new worktree".to_string()
            } else {
                format!("branch {branch}")
            });
        }
        if !bits.is_empty() {
            let bits = bits.join(&format!(" {DOT} "));
            out.push(one(format!("{pad}\u{21B3} {bits}"), Colour::DarkGray));
        }
        let reason = get(get(Some(j), "result"), "reason");
        if state_in(j, &["needs-input", "failed"]) && truthy(reason) {
            let reason = clipped(&to_ps_string(reason), prompt_w as i64);
            out.push(one(format!("{pad}{reason}"), Colour::DarkGray));
        }
    }
}

/// The "cut off, nothing queued" line, each chat with what auto-continue does
/// about it.
fn cut_lines(c: &Ctx, jobs: &[Value], cut: &[CutOff], out: &mut Vec<Line>) {
    let states = conf::read_auto(&c.p.config(), &c.p.auto_state(), c.fl, c.zone)
        .ok()
        .map(|cfg| {
            let live = qrm::live(c).unwrap_or_default();
            let markers = marks::bodies(&c.p.auto_dir(), c.now, c.fl);
            (cfg, live, markers)
        });
    let wall = c.zone.wall(c.now);
    let names: Vec<String> = cut
        .iter()
        .take(4)
        .map(|one| {
            let why = if ieq(&one.why, "overloaded") {
                "529"
            } else {
                "limit"
            };
            let at = one
                .at
                .and_then(Instant::from_timestamp_millis)
                .map_or_else(String::new, |at| c.culture().hh_mm(&c.zone.wall(at)));
            let tag = states
                .as_ref()
                .map_or_else(String::new, |(cfg, live, markers)| {
                    state::state(
                        one,
                        jobs,
                        live,
                        cfg,
                        Some(markers),
                        wall,
                        &CiMap::new(),
                        c.zone,
                        c.fl,
                    )
                    .tag
                });
            let tag = if tag.is_empty() {
                tag
            } else {
                format!(", {tag}")
            };
            format!("{} ({why} {at}{tag})", one.title)
        })
        .collect();
    out.push(one(
        format!("  cut off, nothing queued:  {}", names.join(", ")),
        Colour::Yellow,
    ));
    out.push(one(
        "    chatq '<title>' -Continue  queues a continue for one",
        Colour::DarkGray,
    ));
}

fn done_jobs(c: &Ctx, jobs: &[Value], all: bool, width: i64, out: &mut Vec<Line>) {
    let since = c.now - Duration::hours(24);
    for j in jobs.iter().filter(|j| state_in(j, &["done", "skipped"])) {
        let Some(end) = date(c, j, "endedAt").filter(|end| all || *end > since) else {
            continue;
        };
        let mark = if state_in(j, &["skipped"]) {
            "-"
        } else {
            "\u{2713}"
        };
        let result = get(Some(j), "result");
        let (excerpt, reason) = (get(result, "excerpt"), get(result, "reason"));
        let said = if truthy(excerpt) {
            format!(" {DOT} \"{}\"", to_ps_string(excerpt))
        } else if truthy(reason) {
            format!(" {DOT} {}", to_ps_string(reason))
        } else {
            String::new()
        };
        let branch = to_ps_string(get(get(Some(j), "worktree"), "branch"));
        let branch = if branch.is_empty() {
            branch
        } else {
            format!(" {DOT} branch {branch}")
        };
        let line = format!(
            "  {mark} #{} {}{branch}{said}",
            text(j, "seq"),
            text(j, "title")
        );
        out.push(one(
            format!(
                "{}  {}",
                clipped(&line, width - 8),
                c.culture().hh_mm(&c.zone.wall(end))
            ),
            Colour::DarkGray,
        ));
    }
}

/// A worktree's commits and changes in words.
fn work(commits: i64, changes: usize) -> String {
    let commits = match commits {
        0 => "no commits".to_string(),
        1 => "1 commit".to_string(),
        n => format!("{n} commits"),
    };
    let changes = match changes {
        0 => "clean".to_string(),
        1 => "1 uncommitted change".to_string(),
        n => format!("{n} uncommitted changes"),
    };
    format!("{commits}, {changes}")
}

fn worktrees(c: &Ctx) -> Vec<Line> {
    let entries = qrm::worktree_entries(c);
    let mut out: Vec<Line> = vec![Vec::new()];
    if entries.is_empty() {
        out.push(one(
            "  no worktrees of chatq's - chatq -New <folder> -Worktree makes one",
            Colour::DarkGray,
        ));
        out.push(Vec::new());
        return out;
    }
    let jobs = c.jobs();
    for e in &entries {
        let st = worktree::status(&mut SysGit, e);
        let id = text(e, "jobId");
        let state = jobs
            .iter()
            .find(|j| ieq(&text(j, "id"), &id))
            .map_or_else(|| "job removed".to_string(), |j| text(j, "state"));
        let said = match &st.error {
            Some(_) if !st.exists => "folder gone".to_string(),
            Some(why) => format!("git: {why}"),
            None => work(st.commits, st.changes),
        };
        let colour = if st.error.is_some() || st.changes > 0 {
            Colour::Yellow
        } else {
            Colour::Gray
        };
        out.push(one(
            format!(
                "  #{} {}  {said}  {state}  {}",
                text(e, "seq"),
                text(e, "branch"),
                text(e, "path")
            ),
            colour,
        ));
    }
    for hint in [
        "  chatqrm -Worktrees removes those of finished jobs with no uncommitted changes; a branch with commits stays",
        "  \"folder gone\": deleted by hand, chatqrm -Worktrees prunes it; \"job removed\": its job was; \"git: ...\": git could not say",
    ] {
        out.push(one(hint, Colour::DarkGray));
    }
    out.push(Vec::new());
    out
}

fn open_board(c: &Ctx) -> i32 {
    c.write_board();
    if let Err(why) = open_editor(&c.p.board()) {
        out::error(&format!(
            "  the editor did not start: {why} - the board is data/queue.md"
        ));
        return 1;
    }
    out::say(
        "  opened data/queue.md - Ctrl+Shift+V there for the live preview",
        Colour::DarkGray,
    );
    0
}

/// The editor's choice, as words: `set` is CHATQ_EDITOR, `code` whether one is
/// on PATH; then VISUAL, EDITOR, the system's own. With no wait, its --wait
/// and -w go.
fn editor_words(set: &str, code: bool, visual: &str, editor: &str) -> Vec<String> {
    let spec = if !set.is_empty() {
        set
    } else if code {
        "code --wait"
    } else if !visual.is_empty() {
        visual
    } else if !editor.is_empty() {
        editor
    } else if cfg!(windows) {
        "notepad"
    } else {
        "nano"
    };
    let mut words = spec.split_whitespace().map(String::from);
    let mut out: Vec<String> = words.next().into_iter().collect();
    out.extend(words.filter(|w| !ieq(w, "--wait") && !ieq(w, "-w")));
    out
}

/// The program a bare name runs, found on PATH as PowerShell finds it: a
/// `.cmd` too, which `Command` alone would not look for.
fn on_path(name: &str) -> PathBuf {
    if name.contains(['/', '\\']) {
        return PathBuf::from(name);
    }
    let exts = if cfg!(windows) {
        std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
    } else {
        String::new()
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let with = exts.split(';').filter(|e| !e.is_empty());
        for ext in with.chain(std::iter::once("")) {
            let file = dir.join(format!("{name}{ext}"));
            // on Windows a file with no extension is no program
            let bare = cfg!(windows) && ext.is_empty() && !name.contains('.');
            if !bare && file.is_file() {
                return file;
            }
        }
    }
    PathBuf::from(name)
}

pub(crate) fn open_editor(file: &Path) -> Result<(), String> {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let set = var("CHATQ_EDITOR");
    // a test names its editor, or none is started: never a real VS Code
    if set.is_empty() && req::test_root().is_some() {
        return Ok(());
    }
    let code = on_path("code").is_absolute();
    let words = editor_words(&set, code, &var("VISUAL"), &var("EDITOR"));
    let Some((name, args)) = words.split_first() else {
        return Ok(());
    };
    let notepad = ieq(name, "notepad") || ieq(name, "notepad.exe");
    let mut command = std::process::Command::new(on_path(name));
    command.args(args).arg(file);
    if notepad {
        // left open: it outlives this process, holding none of the shell's
        #[cfg(windows)]
        crate::cmd::keep_handles();
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command.spawn().map(drop).map_err(|e| e.to_string())
    } else {
        command.status().map(drop).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::queue::scratch;
    use chatq_core::culture::Culture;
    use chatq_core::time::{Flavour, Zone, parse_stamp_in};
    use chrono::FixedOffset;

    #[test]
    fn the_editor_is_chosen_as_the_shell_chose_it_and_is_not_waited_for() {
        let words = |a, b, c, d| editor_words(a, b, c, d).join(" ");
        assert_eq!(words("subl -w -n", true, "vim", "ed"), "subl -n");
        assert_eq!(words("", true, "vim", "ed"), "code");
        assert_eq!(words("", false, "vim --wait", "ed"), "vim");
        assert_eq!(words("", false, "", "ed"), "ed");
        let own = if cfg!(windows) { "notepad" } else { "nano" };
        assert_eq!(words("", false, "", ""), own);
    }

    fn colour(c: Colour) -> &'static str {
        match c {
            Colour::Plain => "",
            Colour::DarkGray => "DarkGray",
            Colour::Gray => "Gray",
            Colour::Yellow => "Yellow",
            Colour::Cyan => "Cyan",
            Colour::Red => "Red",
            Colour::Green => "Green",
            _ => "another",
        }
    }

    /// The vector's case laid out in a data/ of its own, and listed.
    fn answer(input: &Value, said: &Value, fl: Flavour, n: usize) -> Vec<String> {
        let s = scratch::new(&format!("cli-list-{n}-{}", fl == Flavour::Core));
        let mut c = s.ctx(&s.request("chatqlist", serde_json::json!({})));
        let minutes = input["utcOffsetMinutes"].as_i64().expect("an offset") as i32;
        let zone = Zone::Fixed(FixedOffset::east_opt(minutes * 60).expect("an offset"));
        let data = s.root.join("data");
        (c.fl, c.env.fl, c.zone, c.env.zone) = (fl, fl, zone, zone);
        let arg = said["culture"].as_str().expect("a culture");
        c.env.culture = Culture::from_arg(arg).expect("a culture the exe reads");
        let now = input["now"].as_str().expect("a now");
        c.now = parse_stamp_in(now, fl, zone).expect("a stamp");
        c.env.claude_home = data.join("claude");
        c.env.user_home = data.join("home");
        let rows = |k: &str| input.get(k).and_then(Value::as_array).cloned();
        for recipe in rows("jobs").unwrap_or_default() {
            let n = recipe["n"].as_i64().expect("a number");
            let mut job = serde_json::json!({
                "id": format!("j{n}"), "seq": n, "title": format!("chat {n}"),
                "provider": "claude", "cwd": "code\\app", "rule": "typed", "kind": "prompt",
                "promptFile": format!("p{n}.md"), "mode": "default", "state": "queued",
                "createdAt": format!("2026-10-14T08:{n:02}:00.0000000Z")
            });
            let fields = job.as_object_mut().expect("an object");
            for (k, v) in recipe.as_object().expect("a recipe") {
                if k == "n" {
                } else if v.is_null() {
                    fields.shift_remove(k);
                } else {
                    fields.insert(k.clone(), v.clone());
                }
            }
            let file = data.join("queue").join(format!("j{n}.json"));
            std::fs::write(file, job.to_string()).expect("a job file");
        }
        for (name, text) in input["prompts"].as_object().into_iter().flatten() {
            let text = text.as_str().expect("a prompt");
            std::fs::write(data.join("queue").join(name), text).expect("a prompt file");
        }
        for fill in rows("fills").unwrap_or_default() {
            let unit = fill["unit"].as_str().expect("a unit");
            let times = fill["times"].as_u64().expect("a count") as usize;
            let file = data
                .join("queue")
                .join(fill["file"].as_str().expect("a file"));
            std::fs::write(file, unit.repeat(times)).expect("a fill");
        }
        for (key, path) in [
            ("state", c.p.state()),
            ("config", c.p.config()),
            ("overlay", c.p.overlay()),
        ] {
            if let Some(v) = input.get(key) {
                std::fs::write(path, v.to_string()).expect("a file");
            }
        }
        for f in rows("files").unwrap_or_default() {
            let file = data.join(f["path"].as_str().expect("a path"));
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
            let lines = f["lines"].as_array().expect("lines");
            let text: String = lines
                .iter()
                .map(|l| format!("{}\n", l.as_str().expect("a line")))
                .collect();
            std::fs::write(&file, text).expect("a file");
            let at = f["mtime"].as_str().expect("a time");
            let at = chrono::DateTime::parse_from_rfc3339(at).expect("a stamp");
            std::fs::File::options()
                .write(true)
                .open(&file)
                .and_then(|h| h.set_modified(at.into()))
                .expect("its time");
        }
        let lock = |on: &str, path: PathBuf| {
            input[on]
                .as_bool()
                .unwrap_or(false)
                .then(|| fsx::try_lock(&path).expect("a lock"))
        };
        let _watcher = lock("watcherRuns", c.p.lock());
        let _overlay = lock("overlayRuns", data.join("overlay.lock"));
        let config = data.join("claude").display().to_string();
        let codex = data.join("codex").display().to_string();
        let homes = Homes {
            config: Some(&config),
            codex: Some(&codex),
        };
        let width = input["width"].as_i64().expect("a width");
        list(&c, input["all"] == true, width, &homes)
            .iter()
            .map(|line| {
                line.iter()
                    .map(|(t, col)| format!("[{}]{t}", colour(*col)))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn the_list_is_the_shells_line_for_line() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/cli-list.json");
        let text = std::fs::read_to_string(file).expect("cli-list.json");
        let vector: Value =
            serde_json::from_str(text.trim_start_matches('\u{FEFF}')).expect("JSON");
        let cases = vector["cases"].as_array().expect("cases");
        let mut wrong = Vec::new();
        for (n, case) in cases.iter().enumerate() {
            for (fl, edition) in [(Flavour::Desktop, "Desktop"), (Flavour::Core, "Core")] {
                let said = case
                    .get("expect")
                    .unwrap_or_else(|| &case["expectByEdition"][edition]);
                let want: Vec<&str> = said["lines"]
                    .as_array()
                    .expect("lines")
                    .iter()
                    .map(|l| l.as_str().expect("a line"))
                    .collect();
                let got = answer(&case["input"], said, fl, n);
                if got != want {
                    wrong.push(format!(
                        "{} ({edition})\n  want {want:#?}\n  got {got:#?}",
                        case["name"]
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// What cli-list.json's status cases do not reach.
    #[test]
    fn a_status_reading_counts_for_ten_minutes_and_names_its_first_incident() {
        let c = Ctx::new(&Request {
            cmd: "chatqlist".into(),
            args: Default::default(),
            cwd: "r".into(),
            loader: "1.0.0".into(),
            root: "r".into(),
            claude: "r".into(),
            core: true,
        });
        let now = c.now.timestamp_millis();
        let said = |ago: i64, status: &str| {
            let svc = serde_json::json!({"providers": [{
                "label": "Claude Code", "page": "https://p", "at": now - ago * 1000,
                "status": status,
                "incidents": [{"name": "first", "link": "http://x"}, {"name": "second"}]
            }]});
            incidents(&c, &svc)
                .into_iter()
                .map(|(line, link, _)| format!("{line} | {link}"))
                .collect::<Vec<_>>()
        };
        let first = ["Claude Code: partial outage - first | https://p"];
        assert_eq!(said(590, "partial_outage"), first);
        assert!(said(610, "partial_outage").is_empty());
        // the clock set back: a reading from the future is not shown
        assert!(said(-60, "partial_outage").is_empty());
        assert!(said(5, "some_new_word").is_empty());
    }

    #[test]
    fn a_worktrees_work_in_words() {
        assert_eq!(work(0, 0), "no commits, clean");
        assert_eq!(work(1, 2), "1 commit, 2 uncommitted changes");
        assert_eq!(work(2, 1), "2 commits, 1 uncommitted change");
    }

    /// A queue whose homes are all its own, and lines as their text.
    fn alone(name: &str) -> (scratch::Scratch, Ctx) {
        let s = scratch::new(name);
        let mut c = s.ctx(&s.request("chatqlist", serde_json::json!({})));
        c.env.claude_home = s.root.join("claude");
        c.env.codex_home = s.root.join("codex");
        c.env.copilot_home = s.root.join("copilot");
        c.env.user_home = s.root.join("home");
        (s, c)
    }

    fn plain(lines: Vec<Line>) -> String {
        lines
            .iter()
            .map(|l| l.iter().map(|(t, _)| t.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn listed(c: &Ctx, all: bool) -> String {
        let config = c.env.claude_home.display().to_string();
        let codex = c.env.codex_home.display().to_string();
        let homes = Homes {
            config: Some(&config),
            codex: Some(&codex),
        };
        plain(list(c, all, 100, &homes))
    }

    #[test]
    fn a_finished_jobs_branch_is_named_and_its_worktree_listed() {
        let (s, c) = alone("qlist-wt");
        assert!(
            plain(worktrees(&c))
                .contains("  no worktrees of chatq's - chatq -New <folder> -Worktree makes one")
        );
        let id = s.job(
            1,
            "done",
            serde_json::json!({"worktree": {"branch": "chatq/1-x"},
                               "endedAt": "2026-01-01T00:00:00.0000000Z"}),
        );
        // deleted by hand: nothing here needs a repository
        let path = s.root.join("gone").display().to_string();
        let mut all = serde_json::Map::new();
        all.insert(
            path.clone(),
            serde_json::json!({"seq": 1, "branch": "chatq/1-x",
                               "repo": s.root.join("norepo").display().to_string(),
                               "base": "base1", "jobId": id}),
        );
        std::fs::write(
            s.root.join("data").join("worktrees.json"),
            Value::Object(all).to_string(),
        )
        .unwrap();
        let text = listed(&c, true);
        assert!(text.contains("branch chatq/1-x"), "{text}");
        let trees = plain(worktrees(&c));
        assert!(
            trees.contains(&format!("  #1 chatq/1-x  folder gone  done  {path}")),
            "{trees}"
        );
    }

    #[test]
    fn a_job_answered_in_its_chat_is_skipped_before_it_is_listed() {
        let (s, c) = alone("qlist-answered");
        let transcript = s.root.join("s.jsonl");
        let typed = r#"{"type":"user","message":{"role":"user","content":"go on"},"uuid":"u","timestamp":"2020-01-02T00:00:00.000Z"}"#;
        std::fs::write(&transcript, format!("{typed}\n")).unwrap();
        let id = s.job(
            1,
            "needs-input",
            serde_json::json!({"path": transcript.display().to_string(),
                               "endedAt": "2020-01-01T00:00:00.0000000Z"}),
        );
        listed(&c, false);
        assert_eq!(s.read(&id).unwrap()["state"], "skipped");
    }
}
