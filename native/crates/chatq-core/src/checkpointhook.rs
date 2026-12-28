//! The checkpoint's PostToolUse hook ([Start-ChatqCheckpointHook](src/ask.ps1),
//! behind the bash gate of its command): a usage look when one is due, and
//! the telling of a chat when its window is armed. It reads no stdin. Vectors:
//! native/vectors/checkpoint-hook.json (tests/vectors/checkpoint-hook.ps1).
//!
//! One difference from PowerShell, in no end state: the gate is written once,
//! with its final value, after the config and the figure are read. PowerShell
//! first puts it a minute on, and a run that died between the two would leave
//! the fallback behind it nothing due to look at.

use crate::askhook::json_string;
use crate::askplugin::checkpoint_percent;
use crate::board::clock_time;
use crate::checkpoint::MARK;
use crate::config::read_config;
use crate::fsx;
use crate::json::{self, ieq};
use crate::paths::Paths;
use crate::reserve;
use crate::time::{Flavour, Instant, Zone};
use chrono::{DateTime, TimeDelta};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// `$script:ChatqCheckpointLookSeconds`
const LOOK_SECONDS: i64 = 300;

/// One call of the hook: the chat's own environment and the command's words.
pub struct Call<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub zone: Zone,
    pub now: Instant,
    /// `$env:CLAUDE_CONFIG_DIR`, empty when unset
    pub config_dir: &'a str,
    /// `$HOME`
    pub user_home: &'a Path,
    pub session: &'a str,
    /// a subagent's call, never told
    pub sub: bool,
}

/// What became of a call.
pub struct End {
    /// `Start-ChatqCheckpointHook`'s word
    pub word: &'static str,
    /// the line for data/logs/ask.log, if any
    pub log: Option<String>,
    /// the gate could not be written, before any marker: the command's
    /// PowerShell line is to do the call over
    pub fall_back: bool,
}

struct Arm {
    key: String,
    label: &'static str,
    percent: f64,
    reset: Instant,
}

/// The call. `tell` writes the one line Claude Code adds to the turn; nothing
/// else is to reach stdout. Never fails: an error is the word `failed`.
pub fn run(c: &Call, tell: &mut dyn FnMut(&str) -> io::Result<()>) -> End {
    let mut fall_back = false;
    flow(c, tell, &mut fall_back).unwrap_or_else(|e| End {
        word: "failed",
        log: Some(format!("checkpoint hook failed: {e}")),
        fall_back,
    })
}

fn end(word: &'static str) -> End {
    End {
        word,
        log: None,
        fall_back: false,
    }
}

fn flow(
    c: &Call,
    tell: &mut dyn FnMut(&str) -> io::Result<()>,
    fall_back: &mut bool,
) -> io::Result<End> {
    let dir = PathBuf::from(&c.paths.data).join("checkpoint");
    let gate = dir.join("gate");
    let (t, key) = read_gate(&gate);
    let epoch = c.now.timestamp();
    let due = epoch >= t;
    let Some(pct) = checkpoint_percent(&read_config(&c.paths.config(), c.fl)) else {
        let _ = fs::remove_file(&gate);
        return Ok(end("off"));
    };
    let mut armed = None;
    if due || key != "-" {
        let default = c.user_home.join(".claude");
        let dir = c.config_dir;
        let home = if dir.is_empty()
            || ieq(
                dir.trim_end_matches(['\\', '/']),
                &default.to_string_lossy(),
            ) {
            ""
        } else {
            dir
        };
        let usage = reserve::overlay_usage(c.paths, c.fl);
        if let Some(figure) = reserve::figure(&usage, "claude", home, c.now) {
            armed = arm(figure, pct, c.now);
        }
    }
    let armed_key = armed.as_ref().map_or("-", |a| a.key.as_str());
    // a key the window no longer has goes to "-" at once, a new one is taken
    let next = if due {
        Some(epoch + LOOK_SECONDS)
    } else {
        (!ieq(armed_key, &key)).then_some(t)
    };
    if let Some(next) = next {
        fsx::save_text(&gate, &format!("{next} {armed_key}\n")).inspect_err(|_| {
            *fall_back = true;
        })?;
    }
    if due {
        prune(&dir.join("told"), c.now);
    }
    let Some(a) = armed else {
        return Ok(end("not armed"));
    };
    if c.sub {
        return Ok(end("a subagent"));
    }
    if !is_session(c.session) {
        return Ok(end("no session"));
    }
    let told = dir.join("told").join(&a.key);
    fs::create_dir_all(&told)?;
    let marker = told.join(c.session);
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker)
    {
        Ok(_) => {}
        // .NET's UnauthorizedAccessException is no IOException
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
        Err(_) => return Ok(end("told already")),
    }
    let line = format!(
        "{{\"hookSpecificOutput\":{{\"hookEventName\":\"PostToolUse\",\"additionalContext\":{}}}}}",
        json_string(&say(&a, c.now, c.zone))
    );
    // the marker says "told", so it goes again if the telling did not happen
    if let Err(e) = tell(&line) {
        let _ = fs::remove_file(&marker);
        return Err(e);
    }
    Ok(End {
        word: "told",
        log: Some(format!(
            "checkpoint: {} told - {} at {}%",
            c.session,
            a.label,
            a.percent.floor() as i64
        )),
        fall_back: false,
    })
}

/// data/checkpoint/gate, `<next look, epoch seconds> <key|->`. One that does
/// not read is a look due with no key.
fn read_gate(path: &Path) -> (i64, String) {
    let none = (0, "-".to_string());
    let Ok(bytes) = fs::read(path) else {
        return none;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut words = text.trim_start_matches('\u{feff}').split_whitespace();
    let t = match words.next() {
        None => 0,
        Some(w) => match w.parse() {
            Ok(t) => t,
            Err(_) => return none,
        },
    };
    (t, words.next().unwrap_or("-").to_string())
}

/// [Get-ChatqCheckpointArm](src/queue.ps1): the `5h` or `week` window at or
/// past `percent` with its reset ahead; the highest wins, a tie the 5h one.
fn arm(figure: &Value, percent: i64, now: Instant) -> Option<Arm> {
    let mut best: Option<Arm> = None;
    for w in reserve::windows(figure)
        .iter()
        .filter(|w| json::truthy(Some(w)))
    {
        let label = json::to_ps_string(json::get(Some(w), "label")).to_lowercase();
        let label = match label.as_str() {
            "5h" => "5h",
            "week" => "week",
            _ => continue,
        };
        if json::truthy(json::get(Some(w), "limited")) {
            continue;
        }
        let ms = json::get(Some(w), "resetsAt");
        let Some(reset) = reserve::at_of(ms) else {
            continue;
        };
        let pct = reserve::num(json::get(Some(w), "percent"));
        if reset <= now || pct < percent as f64 {
            continue;
        }
        let better = best.as_ref().is_none_or(|b| {
            pct > b.percent || (pct == b.percent && label == "5h" && b.label != "5h")
        });
        if better {
            // to the nearest ten minutes: resets_at jitters between reads
            let min = (reserve::num(ms) / 600_000.0).round() as i64 * 10;
            best = Some(Arm {
                key: format!("{label}-{min}"),
                label,
                percent: pct,
                reset,
            });
        }
    }
    best
}

fn say(a: &Arm, now: Instant, zone: Zone) -> String {
    let win = if a.label == "week" { "weekly" } else { "5h" };
    format!(
        "chatq checkpoint: Claude usage is at {}% of the {win} window, which resets at {}, so this turn may be cut off by the usage limit before it ends. \
Before your next tool call, write a short handoff note as a message of its own, its first line exactly {MARK}, then: the task, what is done, what is half done (files mid-edit, commands or background jobs still running), and the next step. \
At most 15 lines. Do not write it to a file. Then carry on with the work. If the limit does cut you off, the continue sent after the reset quotes this note.",
        a.percent.floor() as i64,
        clock_time(a.reset, now, zone)
    )
}

/// The told folders of windows that reset a day ago and more.
fn prune(told: &Path, now: Instant) {
    let Ok(entries) = fs::read_dir(told) else {
        return;
    };
    for e in entries.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let old = name
            .rsplit_once('-')
            .filter(|(_, m)| m.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|(_, m)| m.parse::<i64>().ok())
            .and_then(|m| DateTime::from_timestamp_millis(m.checked_mul(60_000)?))
            .and_then(|at| at.checked_add_signed(TimeDelta::hours(24)))
            .is_some_and(|at| at < now);
        if old {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// A session id as Claude Code writes it: a UUID, either case.
fn is_session(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
