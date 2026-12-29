//! `cyberdeck` but for `-Print` (print.rs): the settings into config.json's
//! overlay block, and the start, stop and verbs of the overlay. Starting,
//! stopping and the config write are the words the extension calls
//! (words/overlay.rs), so there is one of each.

use super::console;
use crate::out::{self, Colour};
use crate::req::Request;
use crate::words::{self, overlay};
use chatq_core::fsx;
use chatq_core::json::{get, to_pretty, truthy};
use chatq_core::paths::Paths;
use chatq_overlay_collect::actions::{self, ActEnv};
use chatq_overlay_collect::hotkey::parse_hotkey;
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::{Map, Value};

const UNTIL: &str = " - it stays closed until you next sign in, or cyberdeck starts it";

/// What the switches ask to have saved, and what to say of each.
#[derive(Debug, Default)]
struct Set {
    values: Vec<(&'static str, Value)>,
    said: Vec<(String, Colour)>,
}

impl Set {
    fn put(&mut self, key: &'static str, value: impl Into<Value>, said: String) {
        self.values.push((key, value.into()));
        self.said.push((said, Colour::Green));
    }
}

fn text<'a>(r: &'a Request, name: &str) -> Option<&'a str> {
    r.args.get(name).and_then(Value::as_str)
}

/// A whole number within both ends, or the refusal. None: not given.
fn int(r: &Request, name: &str, lo: i64, hi: i64, no: &str) -> Result<Option<i64>, String> {
    match r.args.get(name).and_then(Value::as_i64) {
        None => Ok(None),
        Some(n) if (lo..=hi).contains(&n) => Ok(Some(n)),
        Some(_) => Err(format!("-{name} takes {no}")),
    }
}

/// Every check before anything is written, the lines in PowerShell's order.
fn parse(r: &Request) -> Result<Set, String> {
    let mut s = Set::default();
    let opacity = match r.args.get("Opacity").and_then(Value::as_f64) {
        None => None,
        Some(o) => {
            let o = if o > 1.0 { o / 100.0 } else { o };
            if !(0.3..=1.0).contains(&o) {
                return Err("-Opacity takes 0.3 to 1, or 30 to 100 as a percent".into());
            }
            Some((o * 100.0).round_ties_even() / 100.0)
        }
    };
    let width = int(r, "Width", 260, 800, "260 to 800")?;
    let rows = int(r, "Rows", 1, 30, "1 to 30")?;
    let delay = int(r, "ChipDelay", 100, 3000, "100 to 3000 milliseconds")?;
    let recent = int(r, "Recent", 0, 20, "0 to 20 - 0 for none")?;
    let key = |name: &str| -> Result<Option<String>, String> {
        text(r, name)
            .map(|t| Ok(parse_hotkey(t)?.map_or_else(|| "none".to_string(), |k| k.text)))
            .transpose()
    };
    let (hotkey, console_key, next_key) =
        (key("Hotkey")?, key("ConsoleHotkey")?, key("NextHotkey")?);

    let on = |v: &str| v.eq_ignore_ascii_case("on");
    if let Some(v) = text(r, "AutoStart") {
        // vscode is kept as the word: every reader but a shell's start takes
        // it as on
        let vscode = v.eq_ignore_ascii_case("vscode");
        let (value, said) = if vscode {
            (
                Value::from("vscode"),
                "start with every VS Code window, not a shell: vscode".to_string(),
            )
        } else {
            (
                Value::from(on(v)),
                format!("start with every shell and VS Code window: {v}"),
            )
        };
        s.put("autoStart", value, said);
    }
    if let Some(v) = text(r, "LiveUsage") {
        s.put("liveUsage", on(v), format!("live usage: {v}"));
    }
    if let Some(k) = hotkey {
        s.put("hotkey", k.clone(), format!("hotkey: {k}"));
    }
    if let Some(k) = console_key {
        s.put("consoleHotkey", k.clone(), format!("console hotkey: {k}"));
    }
    if let Some(k) = next_key {
        s.put("nextHotkey", k.clone(), format!("next hotkey: {k}"));
    }
    if let Some(v) = text(r, "Theme") {
        let v = v.to_lowercase();
        s.put("theme", v.clone(), format!("theme: {v}"));
    }
    if let Some(o) = opacity {
        let percent = (o * 100.0).round_ties_even();
        s.put("opacity", o, format!("opacity: {percent}%"));
    }
    if let Some(n) = width {
        let said = format!("width: {n} - kept; the panel is as wide as a tile");
        s.put("width", n, said);
    }
    if let Some(n) = rows {
        s.put("maxRows", n, format!("rows: {n} at most"));
    }
    if let Some(v) = text(r, "Compact") {
        // compact is prompts off: the name from when full rows showed the
        // prompt everywhere; in -Print they still do
        let said =
            format!("compact rows: {v} - for -Print; the panel's row is its tile alone either way");
        s.put("prompts", v.eq_ignore_ascii_case("off"), said);
    }
    if let Some(n) = delay {
        let said = format!("open chip: after a {n} ms rest on a row");
        s.put("chipDelayMs", n, said);
    }
    if let Some(n) = recent {
        let what = if n != 0 {
            format!("the newest {n} not open, under the open ones")
        } else {
            "off".into()
        };
        s.put("recent", n, format!("recent chats: {what}"));
    }
    if let Some(v) = text(r, "UsageView") {
        let v = v.to_lowercase();
        let said = format!("usage as {v} - for -Print; the panel draws a thin bar a window");
        s.put("usageView", v, said);
    }
    let mut switch = |name: &str, key: &'static str, label: &str, yes: &str, no: &str| {
        if let Some(v) = text(r, name) {
            let tail = if on(v) { yes } else { no };
            s.put(key, on(v), format!("{label}: {v}{tail}"));
        }
    };
    switch(
        "CopilotUsage",
        "copilotUsage",
        "Copilot usage",
        " - through the GitHub CLI, gh, when it is logged in",
        "",
    );
    switch(
        "CodexUsage",
        "codexUsage",
        "Codex usage asked live",
        " - through codex app-server, no turn spent",
        " - from what Codex wrote on its last run only",
    );
    switch(
        "AntigravityUsage",
        "antigravityUsage",
        "Antigravity usage",
        " - through agy usage --json, no turn spent",
        " - agy is never run for usage",
    );
    // read raw by the host, at its start and again whenever config.json
    // changes: a reload, never a restart
    switch(
        "ServiceStatus",
        "serviceStatus",
        "service status",
        " - status.claude.com, and status.openai.com with Codex installed, about every 2 minutes",
        " - nothing asked",
    );
    if text(r, "ServiceStatus").is_some() && !cfg!(windows) {
        s.said
            .push(("for the Rust host - Windows only".into(), Colour::Yellow));
    }
    Ok(s)
}

fn say(line: &str, colour: Colour) {
    out::say(&format!("  {line}"), colour);
}

fn failed(why: &str) -> i32 {
    say(why, Colour::Yellow);
    1
}

fn overlay_config(p: &Paths) -> Option<Value> {
    fsx::read_json(&p.config(), words::FL)
}

/// overlay.autoStart is the word vscode: a shell's start leaves the overlay
/// be.
fn vscode_only(p: &Paths) -> bool {
    let cfg = overlay_config(p);
    get(get(cfg.as_ref(), "overlay"), "autoStart")
        .and_then(Value::as_str)
        .is_some_and(|v| v.eq_ignore_ascii_case("vscode"))
}

fn stop(p: &Paths, root: &str) -> i32 {
    let auto = overlay::auto_start_on(p);
    let got = match overlay::stop(&words::args(root, "")) {
        Ok(v) => v,
        Err(why) => return failed(&why),
    };
    match got["result"].as_str().unwrap_or("") {
        "not running" => {
            let tail = if got["kept"] == true && auto {
                UNTIL
            } else {
                ""
            };
            say(
                &format!("the overlay is not running{tail}"),
                Colour::DarkGray,
            );
        }
        "closed" => {
            let after = if !auto {
                ""
            } else if overlay::closed_by_hand(p) {
                UNTIL
            } else if vscode_only(p) {
                " - the next VS Code window starts it again"
            } else {
                " - the next shell or VS Code window starts it again"
            };
            say(&format!("overlay closed{after}"), Colour::DarkGray);
        }
        _ => {
            return failed(
                "asked the overlay to close - it has not yet; data/logs/overlay.log may say why",
            );
        }
    }
    0
}

/// -Unlock, -Lock, -Reset, -Collapse, -Expand: told to a running overlay, or
/// left in overlay-state.json the way the next start reads it.
fn verbs(r: &Request, p: &Paths) -> Result<bool, String> {
    let verbs: Vec<&str> = ["Unlock", "Lock", "Reset", "Collapse", "Expand"]
        .into_iter()
        .filter(|v| r.flag(v))
        .collect();
    if verbs.is_empty() {
        return Ok(false);
    }
    let verbs: Vec<String> = verbs.iter().map(|v| v.to_lowercase()).collect();
    let alive = overlay::alive(p);
    if alive {
        for v in &verbs {
            overlay::tell(p, v);
        }
    } else {
        let path = OverlayPaths::from_data(&p.data).state();
        let mut state = match fsx::read_json(&path, words::FL) {
            Some(Value::Object(o)) => o,
            _ if matches!(path.try_exists(), Ok(false)) => Map::new(),
            // a file of the verbs alone would drop the skin and the position
            _ => return Err("it does not read, so it is left as it is".into()),
        };
        for v in &verbs {
            match v.as_str() {
                "unlock" => state.insert("locked".into(), false.into()),
                "lock" => state.insert("locked".into(), true.into()),
                "reset" => {
                    state.insert("x".into(), Value::Null);
                    state.insert("y".into(), Value::Null)
                }
                "collapse" => state.insert("collapsed".into(), true.into()),
                _ => state.insert("collapsed".into(), false.into()),
            };
        }
        fsx::save_text(&path, &to_pretty(&Value::Object(state))).map_err(|e| e.to_string())?;
    }
    let tail = if alive {
        ""
    } else {
        " - applies when it next starts"
    };
    say(&format!("{}{tail}", verbs.join(", ")), Colour::DarkGray);
    Ok(true)
}

fn refresh(p: &Paths) {
    // a wait the endpoint named: said here, not asked through
    let snapshot = fsx::read_json(&p.overlay(), words::FL);
    let held = get(get(snapshot.as_ref(), "header"), "liveHold")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if held > chrono::Utc::now().timestamp_millis()
        && let Some(until) = chrono::DateTime::from_timestamp_millis(held)
    {
        let until = until.with_timezone(&chrono::Local).format("%H:%M");
        say(
            &format!(
                "Claude's usage endpoint asked to wait until {until} - asking earlier only gets refused again"
            ),
            Colour::Yellow,
        );
    } else if overlay::tell(p, "refresh") {
        let cfg = overlay_config(p);
        // on unless it was switched off
        let codex = get(get(cfg.as_ref(), "overlay"), "codexUsage")
            .is_none_or(|v| v.is_null() || truthy(Some(v)));
        let also = if codex {
            " Codex is asked too."
        } else {
            " Codex's moves only when Codex runs (-CodexUsage off)."
        };
        say(
            &format!("asked Claude for usage now - it shows within a few seconds.{also}"),
            Colour::DarkGray,
        );
    } else {
        say(
            "the overlay is not running - cyberdeck -Print asks once",
            Colour::DarkGray,
        );
    }
}

/// cyberdeck with no switch: shown, or started, and what comes back by itself.
fn open(p: &Paths, root: &str) -> i32 {
    let got = match overlay::open(&words::args(root, "")) {
        Ok(v) => v,
        Err(why) => return failed(&why),
    };
    match got["result"].as_str().unwrap_or("") {
        "shown" => say("the overlay is running - shown", Colour::DarkGray),
        "started" => {
            say(
                "overlay started - top right of the main screen",
                Colour::Green,
            );
            if cfg!(target_os = "macos") {
                say(
                    "untested by hand on a Mac - TESTING.md lists what to check",
                    Colour::DarkGray,
                );
            }
        }
        _ => return failed(got["why"].as_str().unwrap_or("the overlay did not start")),
    }
    say(
        "drag its frame to move it, swipe a chat sideways and click its bin to delete it; its bar collapses, hides and closes it",
        Colour::DarkGray,
    );
    let auto = overlay::auto_start_on(p);
    let dot = '\u{b7}';
    // a close kept until the next sign-in is Windows' alone
    let line = if auto && cfg!(windows) {
        format!(
            "cyberdeck -Stop, or its x, closes it until you next sign in {dot} -AutoStart off keeps it to when you start it"
        )
    } else if auto {
        let shell = if vscode_only(p) { "" } else { "shell and " };
        format!(
            "cyberdeck -Stop closes it {dot} it starts again with every {shell}VS Code window unless -AutoStart off"
        )
    } else {
        format!(
            "cyberdeck -Stop closes it {dot} -AutoStart on brings it back with every shell and VS Code window"
        )
    };
    say(&line, Colour::DarkGray);
    0
}

pub fn run(r: &Request) -> i32 {
    let p = r.paths();
    if r.flag("Stop") {
        return stop(&p, &r.root);
    }
    let set = match parse(r) {
        Ok(s) => s,
        Err(why) => return failed(&why),
    };
    let saved = !set.values.is_empty();
    if saved {
        let auto = set
            .values
            .iter()
            .any(|(k, v)| *k == "autoStart" && truthy(Some(v)));
        let act = ActEnv::new(p.clone(), words::FL, words::ZONE);
        if let Err(why) = actions::with_config(&act, |cfg| {
            overlay::set_overlay(cfg, set.values);
            Ok(())
        }) {
            return failed(&format!("config.json was not saved: {why}"));
        }
        // on asked for by name: a close by hand no longer holds it off
        if auto {
            let _ = chatq_overlay_collect::host::close::clear(
                &OverlayPaths::from_data(&p.data).state(),
                words::FL,
            );
        }
        for (line, colour) in &set.said {
            say(line, *colour);
        }
        overlay::tell(&p, "reload");
    }
    let did = match verbs(r, &p) {
        Ok(did) => did,
        Err(why) => return failed(&format!("overlay-state.json was not saved: {why}")),
    };
    if r.flag("Refresh") {
        refresh(&p);
    }
    if r.flag("Console") {
        return console::run(r);
    }
    if saved || did || r.flag("Refresh") {
        return 0;
    }
    open(&p, &r.root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(args: &str) -> Result<Set, String> {
        let text = format!(r#"{{"v":1,"cmd":"cyberdeck","args":{args},"root":"r"}}"#);
        let r = crate::req::parse(&text, false).unwrap_or_else(|_| panic!("{args}"));
        parse(&r)
    }

    #[test]
    fn a_value_out_of_range_is_refused_and_nothing_is_set() {
        for (args, said) in [
            (
                r#"{"Opacity":0.2}"#,
                "-Opacity takes 0.3 to 1, or 30 to 100 as a percent",
            ),
            (
                r#"{"Opacity":101}"#,
                "-Opacity takes 0.3 to 1, or 30 to 100 as a percent",
            ),
            (r#"{"Width":259}"#, "-Width takes 260 to 800"),
            (r#"{"Rows":0,"Theme":"dark"}"#, "-Rows takes 1 to 30"),
            (
                r#"{"ChipDelay":99}"#,
                "-ChipDelay takes 100 to 3000 milliseconds",
            ),
            (r#"{"Recent":21}"#, "-Recent takes 0 to 20 - 0 for none"),
            (
                r#"{"Hotkey":"O"}"#,
                "hotkey 'O' needs Ctrl, Alt, Shift or Win with the key",
            ),
        ] {
            assert_eq!(asked(args).unwrap_err(), said, "{args}");
        }
    }

    #[test]
    fn the_switches_become_the_overlays_keys() {
        let s = asked(
            r#"{"Opacity":85,"Compact":"On","Hotkey":"","AutoStart":"vscode","Theme":"Light","Recent":0}"#,
        )
        .unwrap();
        let got: Vec<(&str, Value)> = s.values.clone();
        assert_eq!(
            got,
            [
                ("autoStart", Value::from("vscode")),
                ("hotkey", Value::from("none")),
                ("theme", Value::from("light")),
                ("opacity", Value::from(0.85)),
                ("prompts", Value::from(false)),
                ("recent", Value::from(0)),
            ]
        );
        assert_eq!(s.said[3].0, "opacity: 85%");
        assert_eq!(s.said[5].0, "recent chats: off");
    }
}
