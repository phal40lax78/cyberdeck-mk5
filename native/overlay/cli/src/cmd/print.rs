//! `cyberdeck -Print`: one pass of the panel's collector, drawn as
//! the panel's print view. It takes no lock, sends nothing, queues nothing and
//! saves nothing. A live usage figure is asked, and waited for, as that pass's
//! `-Sync` does.

use crate::out::{self, Colour, cell, cells, clipped};
use crate::req::{self, Request};
use chatq_core::board::clock_time;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::time::{Instant, Zone};
use chatq_overlay_collect::config::{Plat, config_value, read_overlay_config};
use chatq_overlay_collect::cycle::{PsInputs, pass};
use chatq_overlay_collect::host::usage::{Cfg, UsageAsk, cred_stamp};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::types::{Ctx, Env, Pass, Seams};
use chatq_overlay_collect::usage_fetch::{self, Fetch, Homes, Limits, Real, Want};
use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// A line's pieces, each in its colour.
type Line = Vec<(String, Colour)>;

pub fn run(r: &Request) -> i32 {
    if r.root.is_empty() || r.claude.is_empty() {
        out::error("  the request names no root or no Claude folder");
        return 64;
    }
    let mut env = Env {
        claude_home: PathBuf::from(&r.claude),
        ..Env::real(r.flavour())
    };
    // under the test variable, no store of the user's own is read
    if let Some(base) = req::test_root() {
        let homes = [&env.codex_home, &env.copilot_home];
        if let Some(why) = req::outside(&homes.map(|h| h.to_str().unwrap_or_default())) {
            out::error(&format!("chatq-cli test guard: {why}"));
            return 1;
        }
        env.user_home = PathBuf::from(base);
    }
    let (snap, tasks) = collect(Path::new(&r.root), &env);
    let width = r.args.get("Width").and_then(Value::as_i64).unwrap_or(0);
    let width = if width < 40 { 100 } else { width as usize };
    for line in lines(&snap, &tasks, width, Utc::now(), env.zone) {
        for (text, colour) in &line {
            out::part(text, *colour);
        }
        out::line("");
    }
    0
}

/// The snapshot of one pass over `root`'s data folder, and what each VS Code
/// window's task file says.
fn collect(root: &Path, env: &Env) -> (Value, Vec<Value>) {
    let paths = OverlayPaths::from_data(&root.join("data").to_string_lossy());
    let plat = Plat {
        windows: cfg!(windows),
        mac: cfg!(target_os = "macos"),
    };
    let mut config = read_overlay_config(&paths.core.config(), plat, env.fl)
        .map_or_else(|| Value::Object(Map::new()), |c| config_value(&c));
    // the restart rows the pass's own; no memory or leak look, which a host's
    // passes alone take
    config["autoContinueCrash"] = false.into();
    config["leakGB"] = 0.into();
    config["memoryWarn"] = 0.into();
    let last = chatq_core::fsx::read_json(&paths.overlay(), env.fl);
    let (usage, why, hold) = usage(&config, last.as_ref(), env);
    let mut ctx = Ctx::default();
    ctx.config.mine = config;
    let mut header = Map::new();
    header.insert("usageWhy".into(), why);
    header.insert("liveHold".into(), hold);
    let ps = PsInputs {
        native_look: true,
        whole: true,
        // the reset ask is a host's to show
        ask_out: true,
        usage,
        header,
        ..PsInputs::default()
    };
    let mut seams = Seams::real();
    seams.sender = Arc::new(|_, _| Ok(()));
    seams.commit = Box::new(|| None);
    seams.sys = Box::new(|_| None);
    seams.sums = Box::new(|| Ok(None));
    let mut p = Pass::start((seams.clock)(), env.zone);
    p.slice_ms = i64::MAX;
    let out = pass(&mut ctx, &ps, &paths, &p, &seams, env);
    let tasks = ctx.tasks.files.into_iter().map(|f| f.data).collect();
    (out.snap, tasks)
}

/// The live figures, as a `-Sync` pass has them: the last snapshot's, and the
/// asks then due, waited for. With them `usageWhy` and `liveHold`.
fn usage(
    config: &Value,
    last: Option<&Value>,
    env: &Env,
) -> (chatq_overlay_collect::usage::Adopted, Value, Value) {
    let cfg = Cfg::of(config);
    let zone = env.zone;
    let claude = env.claude_home.to_string_lossy().into_owned();
    let cx_home =
        chatq_core::blockscan::home_dir("codex", &env.codex_home.to_string_lossy(), &env.user_home);
    let mut st = UsageAsk::default();
    st.restore(last, cfg, &cx_home, Utc::now().timestamp_millis(), zone);
    let cred = || cred_stamp(&env.claude_home);
    let wall = || zone.wall(Utc::now());
    st.relogin(wall(), cfg, cred);
    // a chat at work, as the last snapshot had it, is asked for sooner
    let counts = last.and_then(|s| s.get("counts"));
    let busy = truthy(get(counts, "busy")) || truthy(get(counts, "waiting"));
    let ask = st.due(wall(), cfg, busy, false, None, zone);
    if ask.any() {
        let fetch: Arc<dyn Fetch> = Arc::new(Real {
            version: crate::VERSION.to_string(),
            env: env.clone(),
        });
        let want = Want {
            claude: ask.claude,
            copilot: ask.copilot,
            codex: ask.codex,
            antigravity: ask.antigravity,
        };
        let homes = Homes {
            claude,
            codex: cx_home.clone(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let got = usage_fetch::ask(&fetch, want, &homes, Limits::REAL, &stop);
        st.take(wall(), cfg, ask, &Ok(got), &cx_home, cred, zone);
    }
    let shown = st.shown(wall(), cfg, zone);
    (shown.adopted, shown.why, shown.hold)
}

fn list(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().filter(|x| truthy(Some(*x))).collect(),
        Some(v) if truthy(Some(v)) => vec![v],
        _ => Vec::new(),
    }
}

fn text(v: &Value, k: &str) -> String {
    to_ps_string(v.get(k))
}

fn at_ms(v: Option<&Value>) -> Option<Instant> {
    let ms = v.and_then(Value::as_f64).filter(|ms| *ms != 0.0)?;
    DateTime::from_timestamp_millis(ms as i64)
}

/// A reset in words: a countdown inside a day, a weekday after.
fn reset_in(w: &Value, now: Instant, zone: Zone) -> String {
    let Some(at) = at_ms(w.get("resetsAt")) else {
        return String::new();
    };
    let s = (at - now).num_milliseconds() as f64 / 1000.0;
    if s <= 0.0 {
        return "reset".into();
    }
    if s >= 86400.0 {
        return zone.wall(at).format("%a %H:%M").to_string();
    }
    let m = (s / 60.0).floor() as i64;
    if m >= 60 {
        format!("{}h {}m", m / 60, m % 60)
    } else if m >= 1 {
        format!("{m}m")
    } else {
        format!("{}s", s.ceil() as i64)
    }
}

/// The window a reset is shown for: the latest window at its limit with a
/// reset ahead, else 5h while its reset is ahead.
fn reset_window(windows: &[&Value], now: Instant) -> Option<String> {
    let ahead = |w: &Value| at_ms(w.get("resetsAt")).filter(|at| *at > now);
    let mut best: Option<(Instant, String)> = None;
    for w in windows {
        if let Some(at) = ahead(w).filter(|_| truthy(w.get("limited")))
            && best.as_ref().is_none_or(|(b, _)| at > *b)
        {
            best = Some((at, text(w, "label")));
        }
    }
    best.map(|(_, label)| label).or_else(|| {
        windows
            .iter()
            .any(|w| text(w, "label").eq_ignore_ascii_case("5h") && ahead(w).is_some())
            .then(|| "5h".into())
    })
}

/// A status's colour; a task's end takes idle's or cutoff's.
fn status_colour(status: &str) -> Colour {
    match status.to_ascii_lowercase().as_str() {
        "waiting" | "needs-input" => Colour::Yellow,
        "cutoff" => Colour::DarkYellow,
        "busy" => Colour::Green,
        "running" => Colour::Blue,
        "idle" => Colour::DarkGray,
        "queued" => Colour::Magenta,
        _ => Colour::Plain,
    }
}

/// [cell] with the PowerShell's "nothing at all" for no room.
fn padded(s: &str, width: i64) -> String {
    if width <= 0 {
        String::new()
    } else {
        cell(s, width as usize)
    }
}

fn usage_lines(u: &Value, bars: bool, now: Instant, zone: Zone, out: &mut Vec<Line>) {
    use Colour::{Cyan, DarkGray, Gray, Red, Yellow};
    let windows = list(u.get("windows"));
    let name_colour = if truthy(u.get("stale")) {
        DarkGray
    } else {
        Gray
    };
    let provider = text(u, "provider");
    let status = text(u, "status");
    if !bars {
        let mut line = vec![(format!("  {provider:<8}"), name_colour)];
        let rw = reset_window(&windows, now);
        for (i, w) in windows.iter().enumerate() {
            if i > 0 {
                line.push((" \u{b7} ".into(), DarkGray));
            }
            let label = text(w, "label");
            line.push((format!("{label} "), DarkGray));
            let severity = text(w, "severity");
            let c = if truthy(w.get("limited")) || severity.eq_ignore_ascii_case("critical") {
                Red
            } else if severity.eq_ignore_ascii_case("warning") {
                Yellow
            } else {
                Gray
            };
            line.push((format!("{}%", text(w, "percent")), c));
            if rw.as_ref().is_some_and(|r| r.eq_ignore_ascii_case(&label))
                && let Some(at) = at_ms(w.get("resetsAt")).filter(|at| *at > now)
            {
                line.push((format!(" resets {}", clock_time(at, now, zone)), DarkGray));
            }
        }
        line.push((format!("   {status}"), DarkGray));
        out.push(line);
        return;
    }
    for (i, w) in windows.iter().enumerate() {
        let name = if i == 0 { provider.as_str() } else { "" };
        let percent = w.get("percent").and_then(Value::as_f64).unwrap_or(0.0);
        // [Math]::Round, half to even
        let fill = (percent.clamp(0.0, 100.0) / 10.0).round_ties_even() as usize;
        let bar = format!("[{}{}]", "#".repeat(fill), "-".repeat(10 - fill));
        let severity = match text(w, "severity").to_ascii_lowercase().as_str() {
            "normal" => Cyan,
            "warning" => Yellow,
            "critical" => Red,
            _ => Colour::Plain,
        };
        let mut tail = format!("   {}", reset_in(w, now, zone));
        if !name.is_empty() && !status.is_empty() {
            tail.push_str(&format!("   {status}"));
        }
        out.push(vec![
            (format!("  {name:<7}{:<12}", text(w, "label")), name_colour),
            (bar, severity),
            (
                format!(" {:>4}%", text(w, "percent")),
                if truthy(w.get("limited")) { Red } else { Gray },
            ),
            (tail, DarkGray),
        ]);
    }
}

/// The print view's lines, pinned by native/vectors/overlay-print.json.
fn lines(snap: &Value, tasks: &[Value], width: usize, now: Instant, zone: Zone) -> Vec<Line> {
    use Colour::{Cyan, DarkCyan, DarkGray, Gray, Plain, Red, Yellow};
    let blank = || vec![(String::new(), Plain)];
    let header = snap.get("header");
    let config = snap.get("config");
    let bars = to_ps_string(get(config, "usageView")).eq_ignore_ascii_case("bars");
    let width = width as i64;
    let mut out: Vec<Line> = vec![blank()];
    for u in list(get(header, "usage")) {
        usage_lines(u, bars, now, zone, &mut out);
    }
    for n in list(get(header, "notes")) {
        let c = match text(n, "tone").as_str() {
            "warn" => Yellow,
            "error" => Red,
            _ => DarkGray,
        };
        out.push(vec![(format!("  {}", text(n, "text")), c)]);
    }
    out.push(blank());
    // a task's row is drawn below, from its window's file
    let rows: Vec<&Value> = list(snap.get("rows"))
        .into_iter()
        .filter(|r| text(r, "kind") != "task")
        .collect();
    if rows.is_empty() {
        out.push(vec![("  no chats open".into(), DarkGray)]);
    }
    let proj_of = |r: &Value| {
        let p = text(r, "project");
        if p.is_empty() { p } else { format!("{p}  ") }
    };
    let len = |s: &str| cells(s) as i64;
    for r in rows {
        let mut right = text(r, "stateText");
        // a cut-off row in full here: the console has the width
        let long = to_ps_string(get(r.get("auto"), "long"));
        if !long.is_empty() {
            right = long;
        }
        let proj = proj_of(r);
        let term = match text(r, "where").as_str() {
            "terminal" => ">_ ",
            "run" => "|> ",
            _ => "",
        };
        let room = width - 6 - len(&right) - len(&proj) - term.len() as i64;
        let status = text(r, "status");
        let mark = if status == "queued" { 'o' } else { '*' };
        let mut line = vec![(format!("  {mark} "), status_colour(&status))];
        if !term.is_empty() {
            line.push((term.into(), DarkGray));
        }
        line.push((proj, Cyan));
        line.push((padded(&text(r, "title"), room), Plain));
        let first = r.get("rank").and_then(Value::as_f64) == Some(0.0);
        line.push((format!(" {right}"), if first { Yellow } else { DarkGray }));
        out.push(line);
        if truthy(r.get("prompt")) && truthy(get(config, "prompts")) {
            let prompt = clipped(&text(r, "prompt"), width - 8);
            out.push(vec![(format!("      {prompt}"), DarkGray)]);
        }
    }
    // what VS Code's windows run or have queued, and what ended there
    for data in tasks {
        for state in ["running", "queued", "ended"] {
            for k in list(data.get(state)) {
                let (say, as_status) = if state != "ended" {
                    (state.to_string(), state)
                } else if k.get("exitCode").and_then(Value::as_i64) == Some(0) {
                    ("done".to_string(), "idle")
                } else {
                    (format!("failed, exit {}", text(k, "exitCode")), "cutoff")
                };
                let mark = if state == "queued" { 'o' } else { '*' };
                out.push(vec![
                    (format!("  {mark} "), status_colour(as_status)),
                    ("[task] ".into(), DarkGray),
                    (format!("{}  ", text(k, "folder")), Cyan),
                    (clipped(&text(k, "name"), width - 24), Plain),
                    (format!(" {say}"), DarkGray),
                ]);
            }
        }
    }
    // the newest chats not open
    let recent = list(snap.get("recent"));
    if !recent.is_empty() {
        out.push(blank());
        out.push(vec![("  Recent".into(), DarkGray)]);
        for r in recent {
            let right = text(r, "stateText");
            let proj = proj_of(r);
            let room = width - 6 - len(&right) - len(&proj);
            out.push(vec![
                ("  - ".into(), DarkGray),
                (proj, DarkCyan),
                (padded(&text(r, "title"), room), Gray),
                (format!(" {right}"), DarkGray),
            ]);
        }
    }
    out.push(blank());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn name(c: Colour) -> &'static str {
        match c {
            Colour::Plain => "",
            Colour::DarkGray => "DarkGray",
            Colour::Gray => "Gray",
            Colour::Yellow => "Yellow",
            Colour::DarkYellow => "DarkYellow",
            Colour::Cyan => "Cyan",
            Colour::DarkCyan => "DarkCyan",
            Colour::Red => "Red",
            Colour::Green => "Green",
            Colour::Blue => "Blue",
            Colour::Magenta => "Magenta",
            Colour::Screen => "Screen",
            Colour::BlackOnWhite => "BlackOnWhite",
        }
    }

    /// native/vectors/overlay-print.json, the print view's words
    /// and colours under both PowerShells.
    #[test]
    fn the_lines_are_the_powershells() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/overlay-print.json");
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let input = &case["input"];
            let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
            let now = DateTime::parse_from_rfc3339(input["now"].as_str().unwrap())
                .unwrap()
                .with_timezone(&Utc);
            let tasks = input["tasks"].as_array().unwrap();
            let width = input["width"].as_u64().unwrap() as usize;
            let got: Vec<Value> = lines(&input["snap"], tasks, width, now, zone)
                .iter()
                .map(|l| {
                    json!(
                        l.iter()
                            .map(|(t, c)| [t.as_str(), name(*c)])
                            .collect::<Vec<_>>()
                    )
                })
                .collect();
            assert_eq!(Value::Array(got), case["expect"], "{}", case["name"]);
        }
    }
}
