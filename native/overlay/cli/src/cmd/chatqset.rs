//! chatq's switches that set a setting and queue nothing: -Reserve,
//! -Checkpoint, -LiveIn and -AutoContinue. Each is refused beside anything
//! that would queue, so a prompt typed with one is never taken as queued.

use crate::cmd::chatq::{is_number, no, pick_chat, print_pick};
use crate::cmd::queue::Ctx;
use crate::cmd::rows;
use crate::out::{self, Colour};
use crate::req::{self, Request};
use crate::target::find_job;
use chatq_core::autoscan::{self, conf};
use chatq_core::hooklive::{self, Homes, Tool};
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::{askplugin, config, configfile, fsx, launch};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::{autochat, autochip, paths};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// What the shell adds to a request, no switch of the user's.
const BRIDGES: [&str; 6] = [
    "Ps",
    "Culture",
    "Width",
    "SpareMinutes",
    "SpareError",
    "SpareNote",
];

/// Whether a switch outside `allowed` was given.
fn beside(r: &Request, allowed: &[&str]) -> bool {
    r.args
        .keys()
        .any(|k| !allowed.contains(&k.as_str()) && !BRIDGES.contains(&k.as_str()))
}

fn dim(text: &str) {
    out::say(text, Colour::DarkGray);
}

fn green(text: &str) {
    out::say(text, Colour::Green);
}

/// The key of `map` that is `name` in any case, else `name`.
fn key(map: &Map<String, Value>, name: &str) -> String {
    map.keys()
        .find(|k| *k == name)
        .or_else(|| map.keys().find(|k| ieq(k, name)))
        .cloned()
        .unwrap_or_else(|| name.to_string())
}

/// usage.`name` in config.json set, or removed; the rest of usage as it was.
fn set_usage(c: &Ctx, name: &str, value: Option<Value>) -> Result<(), String> {
    set_in(c, "usage", name, value)
}

/// `block`.`name` in config.json, as [set_usage].
fn set_in(c: &Ctx, block: &str, name: &str, value: Option<Value>) -> Result<(), String> {
    configfile::change(&c.p, c.fl, |map| {
        let usage = key(map, block);
        match value {
            Some(v) => {
                let u = map.entry(usage).or_insert_with(|| json!({}));
                if !u.is_object() {
                    *u = json!({});
                }
                if let Some(u) = u.as_object_mut() {
                    let k = key(u, name);
                    u.insert(k, v);
                }
                Ok(true)
            }
            None => {
                let Some(u) = map.get_mut(&usage).and_then(Value::as_object_mut) else {
                    return Ok(false);
                };
                let k = key(u, name);
                Ok(u.remove(&k).is_some())
            }
        }
    })
    .map_err(|e| e.to_string())
}

fn unsaved(why: &str) -> i32 {
    no(&format!("  could not save it: {why}"))
}

/// `5h=20,week=15`, each window once, 1 to 99.
fn reserve_value(text: &str) -> Option<(Option<u32>, Option<u32>)> {
    static SPLIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[,;\s]+").expect("the split pattern is valid"));
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(5h|week)=([0-9]{1,2})%?$").expect("the part pattern is valid")
    });
    let (mut five, mut week) = (None, None);
    for p in SPLIT.split(text).filter(|p| !p.is_empty()) {
        let m = PART.captures(p)?;
        let n: u32 = m[2].parse().ok().filter(|n| *n >= 1)?;
        let slot = if m[1].eq_ignore_ascii_case("5h") {
            &mut five
        } else {
            &mut week
        };
        if slot.replace(n).is_some() {
            return None;
        }
    }
    (five.is_some() || week.is_some()).then_some((five, week))
}

pub fn reserve(c: &Ctx, r: &Request) -> i32 {
    if beside(r, &["Reserve"]) {
        return no("  -Reserve sets a setting and queues nothing - run it on its own");
    }
    let v = r.text("Reserve").trim();
    let mut set = None;
    if !v.eq_ignore_ascii_case("off") {
        let Some(got) = reserve_value(v) else {
            return no(
                "  -Reserve takes 5h=<1-99>,week=<1-99> (the percent kept free) or off - nothing changed",
            );
        };
        set = Some(got);
    }
    let mut said = "  reserve: off".to_string();
    let value = set.map(|(five, week)| {
        let mut o = Map::new();
        let mut bits = Vec::new();
        for (k, n) in [("5h", five), ("week", week)] {
            if let Some(n) = n {
                o.insert(k.into(), n.into());
                bits.push(format!("{n}% of {k}"));
            }
        }
        said = format!("  reserve: keeps {} free for you", bits.join(" and "));
        Value::Object(o)
    });
    if let Err(e) = set_usage(c, "reserve", value) {
        return unsaved(&e);
    }
    green(&said);
    // the watcher reads the reserve each pass, which may be 15 minutes off: a
    // running one looks again now; none is started for it
    if c.alive()
        && let Err(e) = fsx::write_ascii_line(&c.p.wake(), "poke")
    {
        out::error(&format!("  data/wake could not be written: {}", e.kind()));
    }
    0
}

/// Whether Claude Code on Windows has the Git Bash its hooks run in.
fn git_bash() -> bool {
    let set = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH");
    if set.is_some_and(|p| Path::new(&p).is_file()) {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|d| {
            ["git.exe", "git.cmd", "git.bat"]
                .iter()
                .any(|g| d.join(g).is_file())
        })
        .any(|d| {
            d.parent()
                .is_some_and(|root| root.join("bin").join("bash.exe").is_file())
        })
}

/// The plugin brought to what is `want`ed: installed, or taken out.
fn plugin(c: &Ctx, r: &Request, want: askplugin::Want) -> Result<(), String> {
    // a test never runs a claude of the machine's
    if req::test_root().is_some() && std::env::var_os("CHATQ_CLAUDE").is_none_or(|v| v.is_empty()) {
        return Err("chatq-cli test guard: no CHATQ_CLAUDE".into());
    }
    let home = chatqd::claudecli::home(&c.p.root);
    let claude_home = if r.claude.is_empty() {
        chatqd::claudecli::claude_home(&home)
    } else {
        PathBuf::from(&r.claude)
    };
    let claude = chatqd::claudecli::Claude {
        fl: c.fl,
        home,
        claude_home,
        spool: Path::new(&c.p.data).join("ask-cli.chatq.err"),
    };
    claude.with_setup(&c.p, c.now, want, |setup, cli| {
        if want.any() {
            askplugin::install(setup, cli).map_err(|e| e.to_string())?
        } else {
            askplugin::uninstall(setup, cli)
        }
    })
}

pub fn checkpoint(c: &Ctx, r: &Request) -> i32 {
    if beside(r, &["Checkpoint"]) {
        return no("  -Checkpoint sets a setting and queues nothing - run it on its own");
    }
    let v = r.text("Checkpoint").trim();
    let gate = Path::new(&c.p.data).join("checkpoint").join("gate");
    if v.eq_ignore_ascii_case("off") {
        let was = askplugin::checkpoint_percent(&config::read_config(&c.p.config(), c.fl));
        if let Err(e) = set_usage(c, "checkpoint", None) {
            return unsaved(&e);
        }
        let _ = std::fs::remove_file(&gate);
        if was.is_some() {
            // the plugin goes when the questions do not want it either, else
            // it is updated without the hook
            let cfg = config::read_config(&c.p.config(), c.fl);
            let want = askplugin::wanted(&cfg, askplugin::saver_on(&c.p), c.fl);
            if let Err(say) = plugin(c, r, want) {
                out::error(&format!(
                    "  the hook is still in the plugin chatq-ask - {say}; run it again"
                ));
            }
        }
        green("  checkpoint: off");
        return 0;
    }
    static PERCENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([0-9]{2})%?$").expect("the percent pattern is valid"));
    let Some(pct) = PERCENT
        .captures(v)
        .and_then(|m| m[1].parse::<i64>().ok())
        .filter(|n| (50..=99).contains(n))
    else {
        return no(
            "  -Checkpoint takes 50 to 99 (the percent of a usage window) or off - nothing changed",
        );
    };
    if !cfg!(windows) {
        return no("  -Checkpoint is for Windows only - nothing changed");
    }
    if !git_bash() {
        return no(
            "  -Checkpoint needs Git Bash, which Claude Code runs its hooks in, and none is found (CLAUDE_CODE_GIT_BASH_PATH is not set to a bash.exe, and no git on the PATH has bin\\bash.exe in its install folder) - nothing changed",
        );
    }
    let mut cfg = config::read_config(&c.p.config(), c.fl);
    if let Some(map) = cfg.as_object_mut() {
        let k = key(map, "usage");
        let u = map.entry(k).or_insert_with(|| json!({}));
        if !u.is_object() {
            *u = json!({});
        }
        u["checkpoint"] = pct.into();
    }
    let want = askplugin::wanted(&cfg, askplugin::saver_on(&c.p), c.fl);
    // the hook first: the setting is saved only once that worked
    if let Err(say) = plugin(c, r, want) {
        return no(&format!("  checkpoint stays off - {say}"));
    }
    if let Err(e) = set_usage(c, "checkpoint", Some(pct.into())) {
        return unsaved(&e);
    }
    // told markers of an earlier setting stay: a window told once is told once
    if let Some(dir) = gate.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = fsx::save_text(&gate, "0 -\n") {
        return unsaved(&e.to_string());
    }
    green(&format!(
        "  checkpoint: at {pct}% of the 5h or weekly window, chats at work are asked for a handoff note, and the continue after the reset quotes it"
    ));
    dim(
        "  its hook is in the Claude Code plugin chatq-ask - new chats have it; reload a VS Code window for the chats open in it",
    );
    if !fsx::lock_held(&Path::new(&c.p.data).join("overlay.lock")) {
        out::say(
            "  it reads the overlay's usage figure - start cyberdeck, or no chat is asked",
            Colour::Yellow,
        );
    }
    0
}

/// The folders [hooklive]'s hooks files are in.
pub fn hook_homes() -> Homes {
    Homes {
        user: paths::user_home(),
        codex: paths::codex_home(),
        copilot: paths::copilot_home(),
    }
}

/// `-LiveIn all|none|antigravity,codex,copilotcli`: the CLIs whose chats take
/// a queued prompt while they are open, and a hook of chatq's in each one's
/// file, for the ways that need it.
pub fn live_in(c: &Ctx, r: &Request) -> i32 {
    if beside(r, &["LiveIn"]) {
        return no("  -LiveIn sets a setting and queues nothing - run it on its own");
    }
    let given = r.list("LiveIn");
    let words: Vec<&str> = given
        .iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let on = match words[..] {
        [w] if ieq(w, "all") => Some(Tool::ALL.to_vec()),
        [w] if ieq(w, "none") => Some(Vec::new()),
        [] => None,
        _ => words.iter().map(|w| Tool::of(w)).collect(),
    };
    let Some(on) = on else {
        return no(&format!(
            "  -LiveIn takes antigravity, codex, copilotcli or some of them, or all, or none - not '{}'",
            words.join(",")
        ));
    };
    let exe = launch::hooks_exe(&c.p, env!("CARGO_PKG_VERSION"), c.now);
    if exe.is_none() && !on.is_empty() {
        return no("  -LiveIn needs chatqd, which cannot be used here - nothing changed");
    }
    let on: Vec<Tool> = Tool::ALL.into_iter().filter(|t| on.contains(t)).collect();
    // all is the setting left out, so a CLI chatq learns later is in it
    let list = (on.len() < Tool::ALL.len())
        .then(|| Value::from(on.iter().map(|t| t.word()).collect::<Vec<_>>()));
    if let Err(e) = set_in(c, "live", "chatsIn", list) {
        return unsaved(&e);
    }
    let names = |of: &dyn Fn(&Tool) -> bool| {
        let all: Vec<&str> = (Tool::ALL.iter().filter(|t| of(t)).map(|t| t.name())).collect();
        all.join(", ")
    };
    if !on.is_empty() {
        green(&format!(
            "  a queued prompt goes into an open chat: {}",
            names(&|t| on.contains(t))
        ));
    }
    if on.len() < Tool::ALL.len() {
        green(&format!(
            "  it waits for the turn to end, or the chat to be closed: {}",
            names(&|t| !on.contains(t))
        ));
    }
    let homes = hook_homes();
    let mut code = 0;
    for tool in Tool::ALL {
        let (name, want) = (tool.name(), on.contains(&tool));
        let file = homes.file(tool);
        let shown = file.display();
        if want && !homes.used(tool) {
            dim(&format!(
                "  {name} has no chats here yet - its hook goes in at a start of the watcher once it has"
            ));
            continue;
        }
        match hooklive::sync(
            tool,
            &homes,
            exe.as_deref().filter(|_| want),
            &c.p.root,
            want,
            c.fl,
        ) {
            Ok(true) if want => {
                dim(&format!(
                    "  {name}: chatq's hook is in {shown} - a chat open now has it once it is opened again"
                ));
                if tool == Tool::Codex {
                    out::say(
                        "  Codex runs no new hook until you trust it: start codex, type /hooks and pick chatq's",
                        Colour::Yellow,
                    );
                }
            }
            Ok(true) => dim(&format!("  {name}: chatq's hook is taken out of {shown}")),
            Ok(false) => {}
            Err(why) if want => {
                code = no(&format!(
                    "  {name}: no hook, so its prompts wait as before - {shown} was left alone: {why}"
                ));
            }
            Err(why) => {
                code = no(&format!(
                    "  {name}: chatq's hook is still in {shown} - {why}; it does nothing while this is off"
                ));
            }
        }
    }
    code
}

/// A title short enough for a line that says something after it.
fn short(title: &str) -> String {
    if title.encode_utf16().count() <= 24 {
        return title.to_string();
    }
    let head: Vec<u16> = title.encode_utf16().take(23).collect();
    format!(
        "{}\u{2026}",
        String::from_utf16_lossy(&head).trim_end_matches('\u{FFFD}')
    )
}

/// The auto-continue switch's line, and under it what it still leaves running.
fn switch_say(c: &Ctx, value: &str) -> Result<Vec<(String, Colour)>, String> {
    let mut say: Vec<(String, Colour)> = Vec::new();
    match value {
        "on" => {
            say.push(("auto-continue: on - a chat the limit cuts off gets \"continue\" a minute after the reset - one a 529 cuts off, once Claude is back".into(), Colour::Green));
            say.push((
                "  chatq '<title>' -AutoContinue never keeps one out".into(),
                Colour::DarkGray,
            ));
            return Ok(say);
        }
        "ask" => say.push(("auto-continue: ask - once the limit is over, the overlay says how many chats it cut off, and continues them if you say so".into(), Colour::Green)),
        _ => say.push(("auto-continue: off - chats the limit cuts off are only marked; chatq '<title>' -Continue queues one".into(), Colour::Green)),
    }
    let jobs = c.jobs();
    let kept: Vec<&Value> = autochip::auto_jobs(&jobs, "").collect();
    if let Some(first) = kept.first() {
        let field = |n: &str| to_ps_string(get(Some(first), n));
        let n = kept.len();
        let is = if n == 1 { "is" } else { "are" };
        let more = if n > 1 {
            format!(" and {} more", n - 1)
        } else {
            String::new()
        };
        let seq = field("seq");
        say.push((
            format!(
                "  {n} already queued {is} kept: #{seq} {}{more} (chatqrm {seq} drops it)",
                short(&field("title"))
            ),
            Colour::DarkGray,
        ));
    }
    let auto = conf::read_auto(&c.p.config(), &c.p.auto_state(), c.fl, c.zone)?;
    let always: Vec<(String, String)> = auto
        .chats
        .iter()
        .filter(|(_, p)| ieq(&p.auto, "always"))
        .map(|(id, p)| (id.to_string(), p.title.clone()))
        .collect();
    if !always.is_empty() {
        let names: Vec<String> = always
            .iter()
            .take(3)
            .map(|(id, title)| {
                if title.is_empty() {
                    id.chars().take(8).collect()
                } else {
                    title.clone()
                }
            })
            .collect();
        let n = always.len();
        let (s, is) = if n == 1 { ("", "is") } else { ("s", "are") };
        say.push((
            format!(
                "  {n} chat{s} set to always {is} still continued: {}",
                names.join(", ")
            ),
            Colour::DarkGray,
        ));
    }
    Ok(say)
}

pub fn auto_continue(c: &Ctx, r: &Request) -> i32 {
    if beside(
        r,
        &[
            "AutoContinue",
            "WhatIf",
            "Target",
            "Provider",
            "AllProjects",
        ],
    ) {
        return no("  -AutoContinue sets a switch and queues nothing - run it on its own");
    }
    let value = r.text("AutoContinue").to_ascii_lowercase();
    let target = r.list("Target").join(" ").trim().to_string();
    if ["on", "ask", "off"].contains(&value.as_str()) {
        if !target.is_empty() {
            return no(
                "  -AutoContinue on|ask|off is the switch for every chat - for this one, always|never|default",
            );
        }
        return switch(c, r, &value);
    }
    one_chat(c, r, &value, &target)
}

/// The switch for every chat.
fn switch(c: &Ctx, r: &Request, value: &str) -> i32 {
    let say = match switch_say(c, value) {
        Ok(say) => say,
        Err(e) => return unsaved(&e),
    };
    if r.flag("WhatIf") {
        dim(&format!("  -WhatIf: {}", say[0].0));
        return 0;
    }
    let saved = configfile::change(&c.p, c.fl, |map| {
        let k = key(map, "autoContinue");
        // turned on now: only cut-offs from here on are continued
        let was = map.get(&k).and_then(Value::as_str).unwrap_or("");
        if value == "on" && !was.eq_ignore_ascii_case("on") {
            let at = c.zone.wall(c.now);
            let _ = conf::update_auto(&c.p, c.fl, c.zone, |s| s.since = Some(at));
        }
        map.insert(k, value.into());
        Ok(true)
    });
    if let Err(e) = saved {
        return unsaved(&e.to_string());
    }
    // read again: the kept continues and the always chats as they are now
    for (text, colour) in switch_say(c, value).unwrap_or(say) {
        out::say(&format!("  {text}"), colour);
    }
    // a running overlay reads the config again; one not running reads it as
    // it starts
    let data = Path::new(&c.p.data);
    if fsx::lock_held(&data.join("overlay.lock")) {
        let stamp = c.now.format("%Y-%m-%dT%H:%M:%S%.6fZ");
        let _ = fsx::append(&c.p.overlay_cmd(), &format!("{stamp} reload\n"));
    } else if value == "ask" {
        dim("    nothing asks while no overlay runs - cyberdeck starts it");
    } else if value == "on" && !c.alive() {
        dim(
            "    nothing is continued while no overlay or watcher runs - cyberdeck starts the overlay",
        );
    }
    0
}

/// One chat's own: always, never or default.
fn one_chat(c: &Ctx, r: &Request, value: &str, target: &str) -> i32 {
    const NOT_CLAUDE: &str =
        "  auto-continue is for Claude chats - a Codex job chatq runs is continued anyway";
    if target.is_empty() {
        return no(&format!(
            "  -AutoContinue {value} is for one chat - chatq '<title>' -AutoContinue {value}; on|ask|off is the switch for every chat"
        ));
    }
    let Some(rc) = rows::Ctx::of(r) else {
        return 1;
    };
    let (id, title) = if is_number(target) {
        let jobs = c.jobs();
        let Some(job) = find_job(&jobs, target) else {
            return no(&format!("  no job {target}"));
        };
        let field = |n: &str| to_ps_string(get(Some(job), n));
        let sid = field("sessionId");
        if field("provider") != "claude" || sid.is_empty() {
            return no(NOT_CLAUDE);
        }
        let env = autoscan::Env {
            fl: c.fl,
            zone: c.zone,
            claude_home: rc.homes.claude.clone(),
        };
        let row =
            autoscan::row::row_by_id(&c.p, &env, &sid, "claude", &field("path"), &field("cwd"));
        let title = row.map_or_else(|| field("title"), |row| row.title);
        out::part("  -> ", Colour::Plain);
        out::part(&format!("'{title}'"), Colour::Cyan);
        dim(&format!("  the chat of #{}", field("seq")));
        (sid, title)
    } else {
        let pick = match pick_chat(&rc, r, target, "") {
            Ok(pick) => pick,
            Err(why) => return no(&format!("  {why}")),
        };
        print_pick(&rc, &pick, "  ->");
        if !rows::same(&pick.row.provider, "claude") {
            return no(NOT_CLAUDE);
        }
        (pick.row.id, pick.row.title)
    };
    if r.flag("WhatIf") {
        dim("     -WhatIf: nothing changed");
        return 0;
    }
    let act = ActEnv::new(c.p.clone(), c.fl, c.zone);
    match autochat::set_chat(&act, &id, &title, value, "chatq -AutoContinue never") {
        Ok(set) => {
            for (i, m) in set.messages.iter().enumerate() {
                let colour = if i == 0 {
                    Colour::Green
                } else {
                    Colour::DarkGray
                };
                out::say(&format!("  {m}"), colour);
            }
            c.write_board();
            0
        }
        Err(e) => unsaved(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserve_is_taken_whole_or_not_at_all() {
        assert_eq!(reserve_value("5h=20, week=15%"), Some((Some(20), Some(15))));
        assert_eq!(reserve_value("WEEK=5"), Some((None, Some(5))));
        for bad in ["", "5h=0", "5h=100", "5h=1,5h=2", "day=3", "5h=20 x"] {
            assert_eq!(reserve_value(bad), None, "{bad}");
        }
    }
}
