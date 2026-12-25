//! The handover:
//! [Invoke-ChatqHandover](src/watcher.ps1) and
//! [Test-ChatqHandoverOn](src/watcher.ps1). A queued run takes the place of
//! the tab a VS Code window shows the chat in: the windows that hold it are
//! asked, by data/run-state's phase `handover`, to close that tab, each
//! answers in `data/run-ack/<its pid>.json` with that write's id, and the
//! run waits for the answers (3 s), for a closed tab's processes to leave
//! (15 s), and judges the chat again where no tab closed cleanly.
//!
//! [handover] follows the PowerShell line by line over [HandoverIo], which
//! stands for the functions it calls (the registry, the process table, the
//! run-state write, the idle-ended note, the clock and the sleeps) and the
//! watcher.log line. The ack files are read from disk, as
//! [Read-ChatRunAck](src/chatrm.ps1) reads them, so the vector pins their
//! shapes too. The windows' side is extension/extension.js, which writes the
//! answers.
//!
//! Vector: native/vectors/handover.json. Deferred: DEFERRED.md "A
//! `claude -p` that is not chatq's"

use crate::json::{get, ieq, parse_tolerant_in, ps_return, to_ps_string, truthy};
use crate::live::background::instant_of_filetime;
use crate::live::stop::Parent;
use crate::live::types::Entry;
use crate::paths::Paths;
use crate::prelive::{Act, LiveAction};
use crate::runstate::Run;
use crate::time::{Flavour, Instant};
use chrono::TimeDelta;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;

/// `$script:ChatHandoverAckSeconds`: how long the windows are given to
/// answer. No answer in this time is a window with an extension that knows
/// no handover.
pub const ACK_WAIT: f64 = 3.0;
/// `$script:ChatHandoverLeaveSeconds`: how long a closing tab's processes of
/// the chat are given to leave, from the last answer. Claude Code ends one
/// about 7 s after its tab closes.
pub const LEAVE_WAIT: f64 = 15.0;
/// `$script:ChatHandoverPollMs`: how often the answers and the processes are
/// looked at.
pub const POLL_MS: u64 = 250;

/// The three waits: [ACK_WAIT], [LEAVE_WAIT] and [POLL_MS] unless a test's
/// seam shortens them (the `handoverWait` seam).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waits {
    pub ack: f64,
    pub leave: f64,
    pub poll_ms: u64,
}

impl Default for Waits {
    fn default() -> Waits {
        Waits {
            ack: ACK_WAIT,
            leave: LEAVE_WAIT,
            poll_ms: POLL_MS,
        }
    }
}

/// Test-ChatqHandoverOn: config `handover`, on unless `false`. `off` is
/// `$script:ChatHandoverOff` (the `handoverOff` seam), which turns it off
/// whatever the config says. The caller takes the function's output as a
/// condition, so a list of two or more whose `-ne $false` leaves only
/// something false in itself (`["", false]`) is off too. A list of none
/// comes out of Get-ChatField as `$null`, and a list of one as its item.
pub fn on(cfg: &Value, off: bool) -> bool {
    if off {
        return false;
    }
    match get(Some(cfg), "handover") {
        Some(Value::Array(items)) if items.len() > 1 => {
            // `@(...) -ne $false` keeps the items that differ; what is left
            // is the output: nothing, one item (its own truth) or a list
            let kept: Vec<&Value> = items.iter().filter(|v| ne_false(Some(v))).collect();
            match kept.as_slice() {
                [] => false,
                [one] => truthy(Some(one)),
                _ => true,
            }
        }
        Some(Value::Array(items)) => ne_false(items.first()),
        v => ne_false(v),
    }
}

/// `$x -ne $false` for one item: the `$false` is converted to the type of
/// the left side, so `0` and `'False'` equal it and `''` and `'0'` do not.
fn ne_false(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f != 0.0),
        Some(Value::String(s)) => !ieq(s, "False"),
        _ => true,
    }
}

/// Read-ChatRunAck: a window's answer to a handover,
/// `data/run-ack/<its ext host pid>.json`, `{id, answer, at}` - or None. A
/// BOM is let past, and so is a second one (`ReadAllText` takes the first,
/// `TrimStart([char]0xFEFF)` the rest).
pub fn read_ack(p: &Paths, host: i32, fl: Flavour) -> Option<Value> {
    let bytes = fs::read(p.run_ack_dir().join(format!("{host}.json"))).ok()?;
    let mut text = bytes.as_slice();
    while let Some(rest) = text.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        text = rest;
    }
    ps_return(parse_tolerant_in(text, fl).value, fl)
}

/// What [handover] calls, one method for each function of PowerShell's, or
/// the clock.
pub trait HandoverIo {
    /// `Get-Date`
    fn now(&mut self) -> Instant;
    /// `Start-Sleep -Milliseconds`
    fn sleep(&mut self, ms: u64);
    /// [Write-ChatRunState](src/chatrm.ps1) `-Phase handover`: the id of
    /// that write, which the windows answer with.
    fn write_run_state(&mut self, job: &Value, run: &Run) -> String;
    /// [Get-ChatParentProcess](src/live-chats.ps1) (`RunLive::parent_of`).
    fn parent_of(&mut self, e: &Entry) -> Result<Option<Parent>, String>;
    /// [Get-ChatqStillThere](src/live-chats.ps1) (`RunLive::still_there`):
    /// which of `pids` still hold the chat.
    fn still_there(&mut self, home: &str, sid: &str, pids: &[i32]) -> Result<Vec<i32>, String>;
    /// [Add-ChatIdleEnded](src/host-work.ps1) (`RunLive::idle_ended`).
    fn idle_ended(&mut self, sid: &str, host_pid: i32, host_start: Option<Instant>);
    /// [Get-ChatqLiveSessions](src/live-chats.ps1) `-RegistryOnly`
    /// (`RunLive::live_sessions`).
    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String>;
    /// [Resolve-ChatqLiveAction](src/live-chats.ps1) (`RunLive::live_action`)
    /// over `live`, as of now.
    fn live_action(&mut self, job: &Value, live: &[Entry]) -> LiveAction;
    /// [Write-ChatqWatchLog](src/watcher.ps1)
    fn wlog(&mut self, text: &str);
}

/// What the handover came to. `closed` is `Closed`: a window answered
/// `closing`, so a tab is gone and is put back as the run ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Handed {
    /// `in-use`: a window's tab is in front of someone. The run waits, as
    /// for a busy chat, with `Act = @{ Action = 'defer'; Why = 'in-use' }`
    /// - `Why = 'turn'` (`turn`) where every such window said `why:
    /// working`: its chat began a turn, the tab is not what holds the run.
    InUse { closed: bool, turn: bool },
    /// the chat is free: every window's tab closed cleanly (`live` None),
    /// or the chat judged again says nothing holds it
    Left {
        live: Option<Vec<Entry>>,
        closed: bool,
    },
    /// not closed, and the chat is busy or waiting now: the run waits
    Defer {
        act: LiveAction,
        live: Vec<Entry>,
        closed: bool,
    },
    /// the run goes in beside the chat's view: `beside` is `background`,
    /// `timed-out` (a close whose process stayed) or `unsure`
    Beside {
        beside: String,
        live: Vec<Entry>,
        closed: bool,
    },
}

/// `$sid.Substring(0, [Math]::Min(8, $sid.Length))`, in UTF-16 units.
fn short(sid: &str) -> String {
    let u: Vec<u16> = sid.encode_utf16().take(8).collect();
    String::from_utf16_lossy(&u)
}

/// `$t.TotalSeconds` of a span, as PowerShell computes it.
fn seconds(d: TimeDelta) -> f64 {
    d.num_nanoseconds()
        .map_or_else(|| d.num_seconds() as f64, |n| (n / 100) as f64 / 1e7)
}

/// `TotalSeconds.ToString('0.0', $inv)`: rounded half away from zero on the
/// 15 digits .NET formats a double with, which a whole count of 100 ns ticks
/// is exact in.
fn tenths(d: TimeDelta) -> String {
    let ticks = d.num_nanoseconds().map_or(0, |n| n / 100).max(0);
    let t = (ticks + 500_000) / 1_000_000;
    format!("{}.{}", t / 10, t % 10)
}

/// `AddSeconds($s)`
fn secs(s: f64) -> TimeDelta {
    TimeDelta::nanoseconds((s * 1e9) as i64)
}

/// Invoke-ChatqHandover: the run takes the tab's place. `live` is the act's
/// `Live`, the registry's entries of the chat as the pre-run judged them;
/// `run` carries the windows (`host_pids`) and takes the handover's id and
/// `tab_closed` the moment each is known, so an `Err` from later on still
/// leaves the run holding the chat's next one while the window puts the tab
/// back. Err is a throw: the registry or the process table that cannot be
/// read.
pub fn handover(
    io: &mut dyn HandoverIo,
    p: &Paths,
    fl: Flavour,
    job: &Value,
    live: &[Entry],
    run: &mut Run,
    w: &Waits,
) -> Result<Handed, String> {
    let sid = to_ps_string(get(Some(job), "sessionId"));
    let home = to_ps_string(get(Some(job), "home"));
    let short = short(&sid);
    let hosts: Vec<i32> = run.host_pids.iter().copied().filter(|h| *h != 0).collect();
    // each window's own processes of the chat, by the extension host they
    // run under; all of them where that cannot be told
    let mine: Vec<&Entry> = live
        .iter()
        .filter(|e| ieq(&e.session_id, &sid) && (e.kind.is_empty() || ieq(&e.kind, "interactive")))
        .collect();
    let mut by_host: HashMap<i32, Vec<i32>> = HashMap::new();
    // each host's own process, for the note of a tab that closed
    let mut par_of: HashMap<i32, Parent> = HashMap::new();
    for e in &mine {
        let par = io.parent_of(e)?;
        let hp = par.as_ref().map_or(0, |p| p.pid as i32);
        if hp != 0
            && !par_of.contains_key(&hp)
            && let Some(par) = par
        {
            par_of.insert(hp, par);
        }
        by_host.entry(hp).or_default().push(e.pid);
    }
    // an answer from an earlier handover is no answer to this one
    for h in &hosts {
        let _ = fs::remove_file(p.run_ack_dir().join(format!("{h}.json")));
    }
    let t0 = io.now();
    let id = io.write_run_state(job, run);
    run.handover_id = Some(id.clone());
    let mut answers: HashMap<i32, (String, Instant, String)> = HashMap::new();
    loop {
        for h in &hosts {
            if answers.contains_key(h) {
                continue;
            }
            let Some(a) = read_ack(p, *h, fl) else {
                continue;
            };
            if truthy(Some(&a))
                && ieq(&to_ps_string(get(Some(&a), "id")), &id)
                && truthy(get(Some(&a), "answer"))
            {
                let at = io.now();
                let why = to_ps_string(get(Some(&a), "why"));
                answers.insert(*h, (to_ps_string(get(Some(&a), "answer")), at, why));
            }
        }
        if answers.len() >= hosts.len() || seconds(io.now() - t0) >= w.ack {
            break;
        }
        io.sleep(w.poll_ms);
    }
    let said: Vec<String> = hosts
        .iter()
        .map(|h| match answers.get(h) {
            Some((a, _, _)) => format!("{h} {a}"),
            None => format!("{h} no answer"),
        })
        .collect();
    io.wlog(&format!("handover {short}: {}", said.join(", ")));
    // the windows closing their tab - each puts the chat back as the run ends
    let closing: Vec<i32> = hosts
        .iter()
        .copied()
        .filter(|h| answers.get(h).is_some_and(|(a, _, _)| ieq(a, "closing")))
        .collect();
    let closed = !closing.is_empty();
    // kept on the run as soon as it is known, not only in what this returns
    if closed {
        run.tab_closed = true;
    }
    let in_use: Vec<&(String, Instant, String)> = answers
        .values()
        .filter(|(a, _, _)| ieq(a, "in-use"))
        .collect();
    if !in_use.is_empty() {
        // a window that says why - `working`, its chat began a turn - is
        // what the job's words name; one that says none, or any other, is
        // the tab in front. An older window says none: the tab.
        let turn = in_use.iter().all(|(_, _, w)| ieq(w, "working"));
        let what = if turn {
            "its chat works"
        } else {
            "its tab is in use"
        };
        io.wlog(&format!("handover {short}: {what} - the run waits"));
        return Ok(Handed::InUse { closed, turn });
    }
    // the tabs closing: their processes given the time to leave
    let mut timed_out = false;
    if !closing.is_empty() {
        let mut pids: Vec<i32> = closing
            .iter()
            .flat_map(|h| by_host.get(h).cloned().unwrap_or_default())
            .collect();
        if pids.is_empty() {
            pids = mine.iter().map(|e| e.pid).collect();
        }
        let last = closing
            .iter()
            .filter_map(|h| answers.get(h).map(|(_, at, _)| *at))
            .max()
            .unwrap_or(t0);
        let until = last + secs(w.leave);
        let still = loop {
            let still = io.still_there(&home, &sid, &pids)?;
            if still.is_empty() {
                break still;
            }
            if io.now() >= until {
                timed_out = true;
                break still;
            }
            io.sleep(w.poll_ms);
        };
        // Each window whose processes of the chat left with its tab, noted
        // as Show it notes one it ended (Add-ChatIdleEnded): its side bar may
        // still show the chat with nothing of it under it. Not a window
        // whose process stayed: it holds the chat itself.
        for h in &closing {
            let own = by_host.get(h).unwrap_or(&pids);
            if own.iter().any(|x| still.contains(x)) {
                continue;
            }
            let start = par_of
                .get(h)
                .and_then(|par| par.start)
                .and_then(instant_of_filetime);
            io.idle_ended(&sid, *h, start);
        }
        if !timed_out && closing.len() == hosts.len() {
            let after = tenths(io.now() - t0);
            io.wlog(&format!("handover {short}: tab closed after {after} s"));
            return Ok(Handed::Left {
                live: None,
                closed: true,
            });
        }
    }
    // not closed, or not by every window: judged again as it is now
    let live2 = io.live_sessions(&home)?;
    let act2 = io.live_action(job, &live2);
    match act2.action {
        Act::Defer => {
            io.wlog(&format!(
                "handover {short}: the chat is in use now - the run waits"
            ));
            return Ok(Handed::Defer {
                act: act2,
                live: live2,
                closed,
            });
        }
        Act::Run => {
            let after = tenths(io.now() - t0);
            io.wlog(&format!(
                "handover {short}: nothing holds the chat now, after {after} s"
            ));
            return Ok(Handed::Left {
                live: Some(live2),
                closed,
            });
        }
        Act::Stop | Act::Warn => {}
    }
    let beside = if act2.beside {
        "background"
    } else if timed_out {
        "timed-out"
    } else {
        "unsure"
    };
    let how = if timed_out {
        format!("still open after {} s", w.leave)
    } else {
        "its tab not closed".to_string()
    };
    io.wlog(&format!("handover {short}: {how} - running beside it"));
    Ok(Handed::Beside {
        beside: beside.to_string(),
        live: live2,
        closed,
    })
}
