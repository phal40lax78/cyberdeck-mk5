// The details pane's lines (K41, K49, K50): what the WPF console's `Show-ChatConsoleDetails`
// puts in the pane for the job picked, as a list of one-height lines the
// window can draw only those in view of. Pure: `build` takes the job as the
// queue wrote it and what the worker read for it (the auto marker's note, the
// attachments line), and gives the lines.
//
// The pane is one list, not a stack: every line is the same height, so a
// `ListView` draws the few in view, and the text is wrapped here to the pane's
// width ([columns], a wide character two) instead of by the element, which
// could not tell the list how tall each line is. A line too wide for its place
// is elided, not broken.
//
// Over the list the box has one line of its own, the [Head]: what the job is
// and where it stands, and its bin, which cancels a run and removes any other
// job. Requeue goes through the step
// `console-job` (send.rs), and the choices of a waiting job are lines of this
// list, a dropdown each: When, its place in the queue, then Mode and Model, or
// a Codex job's Sandbox (K46). The text box and its buttons are not lines: a
// box that edits cannot be one of a list's one-height rows, so the window holds
// it over the list (queue.rs, view.rs), and [words] says what it is for.

use chatq_core::jobs::{is_continue, state_in};
use chrono::{NaiveDateTime, TimeZone};
use serde_json::Value;

use super::compose::{MODELS, MODES, SANDBOXES};
use super::model::job_status::{Status, date, deferral};
use crate::model::{get, row_openable, s};
use crate::permit::{self, Ask};
use chatq_core::whyheld::WhyHeld;

/// The most columns a line is wrapped at: in a wide window the lines stay a
/// readable length.
pub const WIDTH: usize = 84;

/// What a window spends of its width beside the pane's lines: the box's inset,
/// its padding and the list's scroll bar (view.rs).
const AROUND: f32 = 72.0;
/// The logical pixels a column takes, on the generous side of the 12 px text.
const COL: f32 = 6.0;

/// The columns a wrapped line of the pane holds in a window `window` logical
/// pixels wide.
pub fn columns(window: f32) -> usize {
    (((window - AROUND) / COL) as usize).clamp(20, WIDTH)
}

/// `$script:ChatqDot`
const DOT: char = '\u{b7}';

/// The most history rows shown, `Select-Object -Last 6`.
const HISTORY: usize = 6;

/// What a button in a button line says and does. `off` is drawn dim and takes
/// no click; `on` is the chip that is the one in force (a chip row's, K46).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Btn {
    pub label: String,
    /// the id `act` takes (acts.rs): <what>:<job id>
    pub id: String,
    pub off: bool,
    pub on: bool,
    pub tip: String,
}

/// One line of the pane: text in a tone, or, when `btns` is not empty, a line
/// of buttons (at most three), or - with `chips` - a dropdown's choice: `text`
/// is its label and `btns` its choices, which the window draws as the rows of a
/// dropdown (all of them, the one in force `on`).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// a name `Status.tone` takes: text, dim, faint, warn, error ...
    pub tone: &'static str,
    pub size: f32,
    pub bold: bool,
    pub btns: Vec<Btn>,
    pub chips: bool,
    /// no end of it may be left out: drawn smaller where it has no room
    pub whole: bool,
}

impl Line {
    pub(super) fn text(text: impl Into<String>, tone: &'static str, size: f32) -> Line {
        Line {
            text: text.into(),
            tone,
            size,
            bold: false,
            whole: false,
            btns: Vec::new(),
            chips: false,
        }
    }
}

/// The box's top line: what is picked and where it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    /// `#12`, `task`, "" for a question
    pub seq: String,
    pub title: String,
    pub words: String,
    pub tone: &'static str,
    /// the bin: its words, the id it presses and its tip; an empty id, none
    pub bin: Btn,
}

/// What the box's text is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Words {
    /// a waiting job's own prompt, changed in place
    Prompt,
    /// a message to the job's chat
    Message,
}

/// What the worker read for the job picked, which `build` has no files for.
#[derive(Default)]
pub struct Facts {
    /// `Get-ChatqAutoJobNote`, "" for a job that is not an auto one
    pub auto_note: String,
    /// the tip of Don't continue: not when the cut-off is queued again
    pub dont_tip: String,
    /// `Format-ChatqAttachSummary`, "" for no files
    pub files: String,
    /// the job's `path`, its chat's transcript, is a file: there is a chat to
    /// open (a new chat's first run makes it)
    pub chat_there: bool,
    /// the run's last words in full, from its log; "" for none
    pub reply: String,
    /// the permission requests the run waits on, the next to run out first
    pub asks: Vec<Ask>,
    /// the request whose Allow was clicked once (`Ask::key`), "" for none
    pub sure: String,
    /// Now was the last place picked for it in this window
    pub now_asked: bool,
    /// the seq of the job running in its chat, which it goes after; "" for none
    pub behind: String,
}

/// The columns a character takes: two for what a terminal draws wide.
fn cols(c: char) -> usize {
    let u = c as u32;
    let wide = matches!(u,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF);
    if wide { 2 } else { 1 }
}

/// `text` in lines of at most `width` columns: at the spaces, a word longer
/// than a line cut where the line ends; a new line in the text is kept, and a
/// carriage return dropped.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in para
            .trim_end_matches('\r')
            .split([' ', '\t'])
            .filter(|w| !w.is_empty())
        {
            for (piece, n) in pieces(word, width) {
                if used > 0 && used + 1 + n > width {
                    out.push(std::mem::take(&mut line));
                    used = 0;
                }
                if used > 0 {
                    line.push(' ');
                    used += 1;
                }
                line.push_str(&piece);
                used += n;
            }
        }
        out.push(line);
    }
    out
}

/// A word in parts of at most `width` columns, each with its columns.
fn pieces(word: &str, width: usize) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut part = String::new();
    let mut n = 0;
    for c in word.chars() {
        if n + cols(c) > width {
            out.push((std::mem::take(&mut part), n));
            n = 0;
        }
        part.push(c);
        n += cols(c);
    }
    out.push((part, n));
    out
}

/// The mark of a line that goes on from the one above it, so that where a call
/// has a line's end of its own is seen. No call can show one: it is no letter of
/// [permit::width]'s.
const ON: &str = "\u{21aa} ";
const ON_COLS: usize = 3;

/// A line of a call to be allowed, in lines of at most `width` columns and with
/// every space it has: before a space where there is one in the line's second
/// half, else anywhere.
fn call_lines(text: &str, width: usize) -> Vec<String> {
    let width = width.max(4 * ON_COLS);
    let (mut out, mut line) = (Vec::new(), String::new());
    let mut used = 0;
    // where the last spaces of `line` begin, and the columns before them
    let mut gap = (0, 0);
    for c in text.chars() {
        let n = permit::width(c).unwrap_or(width);
        if used + n > width {
            let (at, before) = gap;
            let (rest, left) = if before * 2 > width {
                (line.split_off(at), used - before)
            } else {
                (String::new(), 0)
            };
            out.push(std::mem::replace(&mut line, format!("{ON}{rest}")));
            used = ON_COLS + left;
            gap = (0, 0);
        }
        if c == ' ' && !line.ends_with(' ') {
            gap = (line.len(), used);
        }
        line.push(c);
        used += n;
    }
    out.push(line);
    out
}

/// `text` as [call_lines] in a line of `cols` columns, none of it left out.
fn whole(text: &str, tone: &'static str, size: f32, cols: usize, out: &mut Vec<Line>) {
    for l in call_lines(text, cols * 9 / 10) {
        let mut l = Line::text(l, tone, size);
        l.whole = true;
        out.push(l);
    }
}

/// When a request runs out, `10:17`.
pub(super) fn until<Tz: TimeZone>(a: &Ask, zone: &Tz) -> String {
    zone.timestamp_millis_opt(a.until)
        .single()
        .map(|d| d.naive_local().format("%H:%M").to_string())
        .unwrap_or_default()
}

/// A run's permission request: what it asks, Allow once and Deny, and the
/// whole call under them, so the buttons are there however long it is. `sure`
/// is an Allow clicked once.
fn ask_lines<Tz: TimeZone>(a: &Ask, sure: bool, cols: usize, zone: &Tz, out: &mut Vec<Line>) {
    let Ask { tool, rid, job, .. } = a;
    if a.answered {
        out.push(Line::text(
            format!("{tool}: answered - the run goes on in a moment"),
            "dim",
            11.0,
        ));
        return;
    }
    let (at, head) = (
        out.len(),
        format!("Asks to run {tool}, until {}", until(a, zone)),
    );
    whole(&head, "waiting", 12.0, cols * 9 / 10, out);
    out[at..].iter_mut().for_each(|l| l.bold = true);
    if !a.about.is_empty() {
        whole(&a.about, "warn", 11.0, cols, out);
    }
    if a.cut {
        lines(
            "Not all of this call is shown - if you cannot tell what it does, deny it",
            "warn",
            11.0,
            cols,
            out,
        );
    }
    out.push(row(vec![
        btn(
            // no narrower once it asks, so Deny does not come under the pointer
            if sure { "Allow - sure?" } else { "Allow once" },
            format!("permit:allow={rid}:{job}"),
            super::tips::ALLOW,
        ),
        btn(
            "Deny",
            format!("permit:deny={rid}:{job}"),
            super::tips::DENY,
        ),
    ]));
    for l in &a.call {
        whole(l, "text", 11.0, cols, out);
    }
}

/// `text` as wrapped lines of `cols` columns in one tone and size.
pub(super) fn lines(text: &str, tone: &'static str, size: f32, cols: usize, out: &mut Vec<Line>) {
    for l in wrap(text, cols) {
        out.push(Line::text(l, tone, size));
    }
}

pub(super) fn btn(label: &str, id: String, tip: &str) -> Btn {
    Btn {
        label: label.into(),
        id,
        off: false,
        on: false,
        tip: tip.into(),
    }
}

/// A button of the step `console-job` (K42, K44, K45): its id is
/// `jobact:<what>:<job id>`.
fn step_btn(label: &str, what: &str, id: &str, tip: &str) -> Btn {
    btn(label, format!("jobact:{what}:{id}"), tip)
}

/// Whether the job's prompt can be edited and saved: a waiting job whose
/// prompt is words, not a continue (`Show-ChatConsoleDetails`).
pub fn editable(job: &Value) -> bool {
    state_in(job, &["queued"])
        && !is_continue(chatq_core::json::get(Some(job), "kind"))
        && !is_continue(chatq_core::json::get(Some(job), "retryAs"))
}

/// What the box's text is for `job`: its prompt while that can be changed,
/// else a message to its chat, where it has one a job can go into; None for a
/// job with neither (a new chat's that never ran).
pub fn words(job: &Value) -> Option<Words> {
    if editable(job) {
        Some(Words::Prompt)
    } else if !s(job, "sessionId").is_empty() && super::send::can_queue(&s(job, "provider")) {
        Some(Words::Message)
    } else {
        None
    }
}

/// The box's top line for `job`: where it stands is `status`, the words at its
/// own time, not the queue's ETA. The bin cancels a run, takes back the
/// continue auto-continue queued, and removes any other job; `asking` is a bin
/// clicked once.
pub fn head(job: &Value, status: &Status, f: &Facts, asking: bool) -> Head {
    let id = s(job, "id");
    let auto = state_in(job, &["queued"]) && get(job, "auto").is_some_and(truthy);
    let mut bin = if auto {
        btn("Don't continue", format!("dontjob:{id}"), &f.dont_tip)
    } else if state_in(job, &["running"]) {
        btn("Cancel", format!("cancel:{id}"), super::tips::CANCEL)
    } else {
        btn("Remove", format!("remove:{id}"), super::tips::REMOVE)
    };
    if asking && !auto {
        bin.label = "sure?".into();
    }
    Head {
        seq: format!("#{}", s(job, "seq")),
        title: s(job, "title"),
        words: status.text.clone(),
        tone: status.tone,
        bin,
    }
}

/// A chip row's words and what a click on one sends: the chip's value, "" for
/// the chat's own.
struct RunAs {
    label: &'static str,
    what: &'static str,
    now: String,
    values: &'static [&'static str],
    own: &'static str,
    /// the words a value has instead of itself
    word: fn(&str) -> &str,
}

/// A chip's value as its own words: a mode's and a model's name.
fn plain_word(v: &str) -> &str {
    v
}

/// The words a sandbox chip has (`Words`): only full access has any.
fn sandbox_word(v: &str) -> &str {
    if v == "danger-full-access" {
        "full access"
    } else {
        v
    }
}

/// A line that is a dropdown: its label and its choices.
fn chips_line(label: &str, btns: Vec<Btn>) -> Line {
    // one line a choice: its list is a dropdown's, so it does not wrap
    Line {
        text: label.into(),
        tone: "dim",
        size: 11.5,
        bold: false,
        whole: false,
        btns,
        chips: true,
    }
}

/// A waiting job's place in the queue ([Set-ChatqJobWhen](src/commands.ps1)),
/// the first of its dropdowns: Now, Next in line and In turn, the one the job
/// holds on. The file has one mark for Now and Next in line, so `asked`, Now
/// picked in this window, tells them apart: a pick that sprang back to Next in
/// line looked refused. A notBefore still ahead is a last row of its own, the
/// one on, with no id: a press on it does nothing.
fn when<Tz: TimeZone>(job: &Value, asked: bool, now: NaiveDateTime, zone: &Tz) -> Line {
    let id = s(job, "id");
    let at = date(get(job, "notBefore"), zone).filter(|t| *t > now);
    let first = at.is_none() && get(job, "first").is_some_and(truthy);
    let choice = |label: &str, what: &str, on: bool, tip: &str| Btn {
        on,
        ..step_btn(label, what, &id, tip)
    };
    let mut chips = vec![
        choice(
            "Now",
            "now",
            first && asked,
            "To the front, and the limit is looked at again: it sends if nothing holds it",
        ),
        choice(
            "Next in line",
            "first",
            first && !asked,
            "At the front of the queue: it still waits for a limit to reset",
        ),
        choice(
            "In turn",
            "turn",
            at.is_none() && !first,
            "Behind what is queued - the continues, then the prompts waiting",
        ),
    ];
    if let Some(t) = at {
        let words = if t.date() == now.date() {
            "At %H:%M"
        } else {
            "At %m-%d %H:%M"
        };
        chips.push(Btn {
            on: true,
            ..btn(&t.format(words).to_string(), String::new(), "")
        });
    }
    chips_line("When", chips)
}

/// A waiting job's mode and model, as the choices under the prompt box set them
/// for a new one ([Set-ChatqJobRunAs](src/commands.ps1)). One set by chatq that
/// the chips do not list is a chip of its own, so the one in force is always
/// filled. A Codex job's mode is its sandbox, its row Sandbox; its model is
/// not offered, as under the prompt box.
fn run_as(job: &Value) -> Vec<Line> {
    let id = s(job, "id");
    let is_new = s(job, "kind").eq_ignore_ascii_case("new");
    let rows: Vec<RunAs> = if s(job, "provider").eq_ignore_ascii_case("codex") {
        vec![RunAs {
            label: "Sandbox",
            what: "mode",
            now: s(job, "mode"),
            values: &SANDBOXES,
            own: "as it ran",
            word: sandbox_word,
        }]
    } else if s(job, "provider").eq_ignore_ascii_case("claude") {
        vec![
            RunAs {
                label: "Mode",
                what: "mode",
                now: s(job, "mode"),
                values: &MODES,
                own: if is_new { "default" } else { "as it ran" },
                word: plain_word,
            },
            RunAs {
                label: "Model",
                what: "model",
                now: s(job, "runModel"),
                values: &MODELS,
                own: if is_new { "default" } else { "its own" },
                word: plain_word,
            },
        ]
    } else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in rows {
        let mut vals: Vec<String> = vec![String::new()];
        vals.extend(r.values.iter().map(|v| (*v).to_string()));
        if !r.now.is_empty() && !vals.iter().any(|v| v.eq_ignore_ascii_case(&r.now)) {
            vals.push(r.now.clone());
        }
        let chips: Vec<Btn> = vals
            .iter()
            .map(|v| Btn {
                on: v.eq_ignore_ascii_case(&r.now),
                ..btn(
                    if v.is_empty() { r.own } else { (r.word)(v) },
                    format!("jobact:{}={v}:{id}", r.what),
                    "",
                )
            })
            .collect();
        out.push(chips_line(r.label, chips));
    }
    out
}

pub(super) fn row(btns: Vec<Btn>) -> Line {
    Line {
        text: String::new(),
        tone: "text",
        size: 11.0,
        bold: false,
        whole: false,
        btns,
        chips: false,
    }
}

/// The line of buttons for `job`, by its state: what can be done to it now
/// besides its bin and its words (none, no line), and under it the dropdowns
/// of a job that waits.
fn buttons<Tz: TimeZone>(job: &Value, f: &Facts, now: NaiveDateTime, zone: &Tz) -> Vec<Line> {
    let id = s(job, "id");
    let state = s(job, "state").to_ascii_lowercase();
    let mut acts = Vec::new();
    match state.as_str() {
        "queued" => {}
        // a Claude chat's run, as the panel's watch chip has it
        "running" => {
            if row_openable(job) {
                acts.push(btn(
                    "Watch in VS Code",
                    format!("jobopen:{id}"),
                    "Watch the run live in its VS Code window",
                ));
            }
        }
        _ => acts.push(step_btn(
            "Requeue",
            "requeue",
            &id,
            "Send it again - as \"continue\" if its prompt already reached the chat",
        )),
    }
    // its chat in VS Code, once there is a transcript to open
    if state != "running" && row_openable(job) && f.chat_there {
        acts.push(btn(
            "Open in VS Code",
            format!("jobopen:{id}"),
            "Open this chat in its VS Code window",
        ));
    }
    let mut out = Vec::new();
    if !acts.is_empty() {
        out.push(row(acts));
    }
    if state == "queued" {
        out.push(when(job, f.now_asked, now, zone));
        out.extend(run_as(job));
    }
    out
}

/// PowerShell's `if ($x)` of a value read from JSON.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(t) => !t.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
    }
}

/// The history's last rows as `MM-dd HH:mm  state  why`.
fn history<Tz: TimeZone>(job: &Value, zone: &Tz) -> Vec<String> {
    let all: Vec<&Value> = match get(job, "history") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(o @ Value::Object(_)) => vec![o],
        _ => Vec::new(),
    };
    all.iter()
        .skip(all.len().saturating_sub(HISTORY))
        .map(|h| {
            let at = date(get(h, "at"), zone)
                .map(|d| d.format("%m-%d %H:%M").to_string())
                .unwrap_or_default();
            format!("{at}  {}  {}", s(h, "state"), s(h, "why"))
        })
        .collect()
}

/// What a waiting job waits for that its top line does not say: a run in its
/// chat, or a busy chat, which [deferral] has no words for.
fn waits_for<Tz: TimeZone>(
    job: &Value,
    f: &Facts,
    now: NaiveDateTime,
    zone: &Tz,
) -> Option<String> {
    if !state_in(job, &["queued"]) {
        return None;
    }
    if !f.behind.is_empty() {
        return Some(WhyHeld::SameChat(f.behind.clone()).words());
    }
    let held = date(get(job, "deferUntil"), zone).is_some_and(|t| t > now);
    (held && s(job, "deferWhy").eq_ignore_ascii_case("busy")).then(|| WhyHeld::Busy.words())
}

/// The lines under the box's text for `job`: what runs it and where, its
/// buttons and dropdowns, the attachments, the run's reply (in full from its
/// log, else the excerpt the job kept), and the last six rows of its history. Wrapped text takes
/// `cols` columns ([columns]).
pub fn build<Tz: TimeZone>(
    job: &Value,
    f: &Facts,
    cols: usize,
    now: NaiveDateTime,
    zone: &Tz,
) -> Vec<Line> {
    let mut out = Vec::new();
    let mode = s(job, "mode");
    out.push(Line::text(
        format!(
            "{} {DOT} {}{} {DOT} {}",
            s(job, "provider"),
            s(job, "kind"),
            if mode.is_empty() {
                String::new()
            } else {
                format!(" {DOT} {mode}")
            },
            s(job, "cwd")
        ),
        "faint",
        11.0,
    ));
    for a in &f.asks {
        ask_lines(a, a.key() == f.sure, cols, zone, &mut out);
    }
    // the continue auto-continue queued: when the limit cut the chat off
    if !f.auto_note.is_empty() {
        lines(&f.auto_note, "dim", 11.0, cols, &mut out);
    }
    // the background command it waits for, when the watcher knew it
    if deferral(job, now, zone).is_some()
        && s(job, "deferWhy") == "background"
        && !s(job, "deferNote").is_empty()
    {
        out.push(Line::text(
            format!("the command: {}", s(job, "deferNote")),
            "dim",
            11.0,
        ));
    }
    if let Some(wait) = waits_for(job, f, now, zone) {
        out.push(Line::text(wait, "dim", 11.0));
    }
    out.extend(buttons(job, f, now, zone));
    if !f.files.is_empty() {
        out.push(Line::text(f.files.as_str(), "faint", 11.0));
    }
    if let Some(result) = get(job, "result").filter(|r| truthy(r)) {
        let kept = get(result, "excerpt").and_then(Value::as_str);
        let said = Some(f.reply.as_str()).filter(|t| !t.is_empty()).or(kept);
        if let Some(said) = said.filter(|t| !t.is_empty()) {
            lines(said, "text", 12.0, cols, &mut out);
        }
        if get(result, "stale").is_some_and(truthy) {
            lines(
                "the chat is open in VS Code - reload that window to see this there",
                "warn",
                11.0,
                cols,
                &mut out,
            );
        }
    }
    for h in history(job, zone) {
        out.push(Line::text(h, "faint", 10.5));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn kst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-11-30T10:00:00", "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn status(text: &str, tone: &'static str) -> Status {
        Status {
            text: text.into(),
            tone,
        }
    }

    fn texts(l: &[Line]) -> Vec<String> {
        l.iter()
            .map(|l| {
                if l.btns.is_empty() {
                    l.text.clone()
                } else {
                    l.btns
                        .iter()
                        .map(|b| b.label.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                }
            })
            .collect()
    }

    fn job(state: &str) -> Value {
        json!({ "id": "j1", "seq": 12, "title": "write the notes", "state": state,
            "provider": "claude", "kind": "followup", "cwd": "C:\\work",
            "sessionId": "abc" })
    }

    fn built(j: &Value, f: &Facts) -> Vec<Line> {
        build(j, f, WIDTH, now(), &kst())
    }

    #[test]
    fn wrap_breaks_at_words_and_cuts_a_word_longer_than_a_line() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(wrap("a\r\nb", 10), ["a", "b"]);
        assert_eq!(wrap("", 10), [""]);
        // a wide character is two columns
        assert_eq!(
            wrap("\u{d55c}\u{ae00}\u{c790}", 4),
            ["\u{d55c}\u{ae00}", "\u{c790}"]
        );
        for l in wrap(&"word ".repeat(200), WIDTH) {
            assert!(l.chars().map(cols).sum::<usize>() <= WIDTH);
        }
    }

    /// A run that asks: what, until when, the buttons, then the whole call.
    #[test]
    fn a_run_that_asks_shows_its_call_and_two_answers() {
        // 10:17 in Korea
        let until = 1_795_914_000_000 + 17 * 60_000;
        let wide = "W".repeat(WIDTH);
        let ask = crate::permit::drawn("j1", "r1", &["git push", &wide], until);
        let mut f = Facts {
            asks: vec![ask],
            ..Facts::default()
        };
        let l = built(&job("running"), &f);
        assert_eq!(
            texts(&l)[1..4],
            [
                "Asks to run Bash, until 10:17",
                "Allow once | Deny",
                "git push"
            ]
        );
        let ids: Vec<&str> = l[2].btns.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["permit:allow=r1:j1", "permit:deny=r1:j1"]);
        // letters wider than most take a line that has room for them
        assert!(l[4].text.len() < WIDTH / 2);
        assert!(l[1].whole && l[3..].iter().take(3).all(|l| l.whole));

        f.sure = f.asks[0].key();
        assert_eq!(built(&job("running"), &f)[2].btns[0].label, "Allow - sure?");
        f.asks[0].cut = true;
        assert!(texts(&built(&job("running"), &f))[2].starts_with("Not all of this call"));
        f.asks[0].answered = true;
        let l = built(&job("running"), &f);
        assert!(
            l.iter()
                .all(|l| !l.btns.iter().any(|b| b.id.starts_with("permit")))
        );
    }

    /// Every space of a call is there, and a line cut here is not taken for one
    /// the call ends.
    #[test]
    fn a_calls_lines_lose_nothing_and_say_which_go_on() {
        assert_eq!(call_lines("  a  b", 40), ["  a  b"]);
        assert_eq!(call_lines("", 40), [""]);
        assert_eq!(
            call_lines("rm -rf \"/c/work/my  old\" x", 24),
            ["rm -rf \"/c/work/my", "\u{21aa}   old\" x"]
        );
        for text in [
            "git push origin main && npm run release -- --tag next".to_string(),
            format!("a{}b", " ".repeat(90)),
            "WM한글✅".repeat(20),
        ] {
            let l = call_lines(&text, 20);
            let back: Vec<&str> = (l.iter())
                .enumerate()
                .map(|(i, l)| {
                    if i == 0 {
                        l
                    } else {
                        l.strip_prefix(ON).unwrap()
                    }
                })
                .collect();
            assert_eq!(back.concat(), text);
            let cols =
                |l: &String| -> usize { l.chars().map(|c| permit::width(c).unwrap_or(2)).sum() };
            assert!(l.iter().all(|l| cols(l) <= 20), "{l:?}");
        }
    }

    #[test]
    fn the_top_line_has_the_title_and_the_words_and_the_lines_start_at_the_provider() {
        let mut j = job("queued");
        j["mode"] = json!("acceptEdits");
        let h = head(&j, &status("queued", "queued"), &Facts::default(), false);
        assert_eq!(
            (h.seq.as_str(), h.title.as_str(), h.words.as_str(), h.tone),
            ("#12", "write the notes", "queued", "queued")
        );
        // neither is said again under it
        let l = texts(&built(&j, &Facts::default()));
        assert_eq!(
            l[0],
            "claude \u{b7} followup \u{b7} acceptEdits \u{b7} C:\\work"
        );
        assert!(!l.iter().any(|t| t.contains("write the notes")));
    }

    /// The box's bin by the job's state: a run is cancelled, a continue that
    /// auto-continue queued is told not to, any other is removed. The two that
    /// ask first say "sure?" while they do.
    #[test]
    fn the_boxes_bin_does_what_the_state_allows() {
        let f = Facts {
            dont_tip: "Not after this reset".into(),
            ..Facts::default()
        };
        let bin = |j: &Value, asking: bool| {
            let b = head(j, &status("", ""), &f, asking).bin;
            (b.label, b.id, b.tip)
        };
        let s3 = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        use super::super::tips;
        assert_eq!(
            bin(&job("running"), false),
            s3("Cancel", "cancel:j1", tips::CANCEL)
        );
        assert_eq!(bin(&job("running"), true).0, "sure?");
        for state in ["queued", "needs-input", "done", "failed"] {
            assert_eq!(
                bin(&job(state), false),
                s3("Remove", "remove:j1", tips::REMOVE),
                "{state}"
            );
            assert_eq!(bin(&job(state), true).0, "sure?", "{state}");
        }
        let mut a = job("queued");
        a["auto"] = json!({ "x": 1 });
        assert_eq!(
            bin(&a, true),
            s3("Don't continue", "dontjob:j1", "Not after this reset")
        );
    }

    /// The box's text: a waiting job's prompt, else a message to the job's
    /// chat, where it has one a job can be queued to.
    #[test]
    fn the_boxes_text_is_the_prompt_or_a_message() {
        assert_eq!(words(&job("queued")), Some(Words::Prompt));
        for state in ["running", "needs-input", "done", "failed"] {
            assert_eq!(words(&job(state)), Some(Words::Message), "{state}");
        }
        // a continue has no prompt of its own to edit
        let mut c = job("queued");
        c["kind"] = json!("continue");
        assert_eq!(words(&c), Some(Words::Message));
        let mut n = job("done");
        n["sessionId"] = json!(null);
        assert_eq!(words(&n), None);
        n["state"] = json!("queued");
        assert_eq!(words(&n), Some(Words::Prompt), "a new chat's own prompt");
        let mut x = job("done");
        x["provider"] = json!("other");
        assert_eq!(words(&x), None);
    }

    #[test]
    fn an_auto_note_and_a_held_command_come_after_the_provider_line() {
        let mut j = job("queued");
        j["deferUntil"] = json!("2026-11-30T05:00:00Z");
        j["deferWhy"] = json!("background");
        j["deferNote"] = json!("npm run build");
        let f = Facts {
            auto_note: "queued by auto-continue: the limit cut this chat off".into(),
            ..Facts::default()
        };
        let l = texts(&built(&j, &f));
        assert!(l[1].starts_with("queued by auto-continue"));
        assert_eq!(l[2], "the command: npm run build");
        // the hold over, no command is said
        j["deferUntil"] = json!("2026-11-30T00:00:00Z");
        assert!(
            !texts(&built(&j, &f))
                .iter()
                .any(|t| t.starts_with("the command"))
        );
    }

    #[test]
    fn buttons_follow_the_state_and_each_has_its_id_and_tip() {
        let f = Facts::default();
        let btns = |j: &Value| -> Vec<Btn> {
            built(j, &f)
                .into_iter()
                .filter(|l| !l.btns.is_empty() && !l.chips)
                .flat_map(|l| l.btns)
                .collect()
        };
        // a waiting job: its place is the When dropdown's, its bin and its
        // paper plane the box's own, so no button is left, and no empty line
        assert!(btns(&job("queued")).is_empty());
        assert!(
            built(&job("queued"), &f)
                .iter()
                .all(|l| l.chips || !l.btns.is_empty() || !l.text.is_empty())
        );
        let d = btns(&job("failed"));
        assert_eq!(d[0].label, "Requeue");
        assert_eq!(d[0].id, "jobact:requeue:j1");
        assert!(d.iter().all(|b| !b.off && !b.tip.is_empty()));
        // no state has the bin's here
        for state in ["queued", "running", "needs-input", "done", "failed"] {
            assert!(!btns(&job(state)).iter().any(|b| {
                ["remove:", "cancel:", "dontjob:"]
                    .iter()
                    .any(|w| b.id.starts_with(w))
            }));
        }
    }

    /// The When line of the job `j`: each choice's words, id and whether it is
    /// on; None for a job with no such line.
    fn when_of(j: &Value) -> Option<Vec<(String, String, bool)>> {
        built(j, &Facts::default())
            .into_iter()
            .find(|l| l.chips && l.text == "When")
            .map(|l| l.btns.into_iter().map(|b| (b.label, b.id, b.on)).collect())
    }

    fn on_of(j: &Value) -> Vec<String> {
        when_of(j)
            .unwrap()
            .into_iter()
            .filter(|c| c.2)
            .map(|c| c.0)
            .collect()
    }

    #[test]
    fn a_waiting_job_says_when_it_goes_and_offers_the_other_places() {
        let choice = |l: &str, id: &str, on: bool| (l.to_string(), id.to_string(), on);
        let plain = [
            choice("Now", "jobact:now:j1", false),
            choice("Next in line", "jobact:first:j1", false),
            choice("In turn", "jobact:turn:j1", true),
        ];
        let mut j = job("queued");
        // neither first nor a set time
        assert_eq!(when_of(&j).unwrap(), plain);
        // first, a stamp: Next in line
        j["first"] = json!("2026-11-30T00:00:00Z");
        assert_eq!(on_of(&j), ["Next in line"]);
        // a time still ahead, today (now is 10:00 KST): a row of its own, the
        // one on, first or not, with no id to press
        j["notBefore"] = json!("2026-11-30T04:00:00Z");
        let w = when_of(&j).unwrap();
        assert_eq!(w.len(), 4);
        assert_eq!(w[3], choice("At 13:00", "", true));
        assert_eq!(on_of(&j), ["At 13:00"]);
        // another day says the day
        j["notBefore"] = json!("2026-12-24T04:00:00Z");
        assert_eq!(on_of(&j), ["At 12-24 13:00"]);
        // a time past, or this very instant, is none
        for past in ["2026-11-30T00:00:00Z", "2026-11-30T01:00:00Z"] {
            j["notBefore"] = json!(past);
            assert_eq!(on_of(&j), ["Next in line"], "{past}");
            assert_eq!(when_of(&j).unwrap().len(), 3);
        }
        j["first"] = json!(null);
        assert_eq!(when_of(&j).unwrap(), plain);
        // the first of the dropdowns: over Mode and Model, over Sandbox for a
        // Codex job, and alone for one with neither
        let labels = |j: &Value| -> Vec<String> {
            built(j, &Facts::default())
                .into_iter()
                .filter(|l| l.chips)
                .map(|l| l.text)
                .collect()
        };
        assert_eq!(labels(&j), ["When", "Mode", "Model"]);
        j["provider"] = json!("codex");
        assert_eq!(labels(&j), ["When", "Sandbox"]);
        assert_eq!(when_of(&j).unwrap(), plain);
        for provider in ["antigravity", "other"] {
            j["provider"] = json!(provider);
            assert_eq!(labels(&j), ["When"], "{provider}");
            assert_eq!(when_of(&j).unwrap(), plain);
        }
        // only a waiting job has it
        for state in ["running", "needs-input", "done", "failed"] {
            assert!(when_of(&job(state)).is_none(), "{state}");
        }
    }

    #[test]
    fn now_stays_picked_until_another_place_is() {
        let on = |j: &Value, now_asked: bool| -> Vec<String> {
            let f = Facts {
                now_asked,
                ..Facts::default()
            };
            built(j, &f)
                .into_iter()
                .find(|l| l.chips && l.text == "When")
                .unwrap()
                .btns
                .into_iter()
                .filter(|b| b.on)
                .map(|b| b.label)
                .collect()
        };
        let mut j = job("queued");
        // the file has not taken the pick
        assert_eq!(on(&j, true), ["In turn"]);
        j["first"] = json!("2026-11-30T00:00:00Z");
        assert_eq!(on(&j, true), ["Now"]);
        assert_eq!(on(&j, false), ["Next in line"]);
        j["notBefore"] = json!("2026-11-30T04:00:00Z");
        assert_eq!(on(&j, true), ["At 13:00"]);
    }

    #[test]
    fn a_waiting_job_says_what_holds_its_chat() {
        let said = |j: &Value, behind: &str| {
            let f = Facts {
                behind: behind.into(),
                ..Facts::default()
            };
            texts(&built(j, &f))
                .into_iter()
                .find(|t| t.starts_with("waits for"))
        };
        let mut j = job("queued");
        assert_eq!(said(&j, ""), None);
        assert_eq!(
            said(&j, "2").unwrap(),
            "waits for #2, which is running in this chat"
        );
        j["deferWhy"] = json!("busy");
        j["deferUntil"] = json!("2026-11-30T05:00:00Z");
        assert_eq!(said(&j, "").unwrap(), "waits for its chat, which is busy");
        // the hold over
        j["deferUntil"] = json!("2026-11-30T00:00:00Z");
        assert_eq!(said(&j, ""), None);
        // the top line has the words of any other hold
        j["deferUntil"] = json!("2026-11-30T05:00:00Z");
        j["deferWhy"] = json!("turn");
        assert_eq!(said(&j, ""), None);
        j["state"] = json!("done");
        assert_eq!(said(&j, "2"), None);
    }

    /// K46: a waiting job's mode and model as choices under its buttons, a line
    /// each, the one in force on; a value chatq set that none lists is a choice
    /// of its own; a Codex job has Sandbox only, with full access's own words;
    /// a job that is not waiting has none.
    #[test]
    fn a_waiting_job_has_run_as_chips_with_the_one_in_force_on() {
        // a chip row: its label, then each chip's words, id and whether it is on
        type ChipRow = (String, Vec<(String, String, bool)>);
        let rows = |j: &Value| -> Vec<ChipRow> {
            built(j, &Facts::default())
                .into_iter()
                .filter(|l| l.chips && l.text != "When")
                .map(|l| {
                    (
                        l.text,
                        l.btns.into_iter().map(|b| (b.label, b.id, b.on)).collect(),
                    )
                })
                .collect()
        };
        let mut j = job("queued");
        j["mode"] = json!("plan");
        let r = rows(&j);
        let labels: Vec<&str> = r.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(labels, ["Mode", "Model"]);
        let words = |i: usize| r[i].1.iter().map(|c| c.0.as_str()).collect::<Vec<_>>();
        assert_eq!(
            words(0),
            [
                "as it ran",
                "default",
                "acceptEdits",
                "auto",
                "plan",
                "bypassPermissions"
            ]
        );
        assert_eq!(words(1), ["its own", "opus", "sonnet", "haiku"]);
        // plan is on, nothing else; the model is the chat's own
        let on: Vec<&str> = r
            .iter()
            .flat_map(|r| &r.1)
            .filter(|c| c.2)
            .map(|c| c.0.as_str())
            .collect();
        assert_eq!(on, ["plan", "its own"]);
        // an empty value is the chat's own, in the id as the click takes it
        assert_eq!(r[0].1[0].1, "jobact:mode=:j1");
        assert_eq!(r[0].1[4].1, "jobact:mode=plan:j1");
        assert_eq!(r[1].1[1].1, "jobact:model=opus:j1");
        // a mode chatq set that is none of the five is a chip of its own, on
        j["mode"] = json!("dontAsk");
        let r = rows(&j);
        assert_eq!(
            r[0].1.last().unwrap(),
            &("dontAsk".into(), "jobact:mode=dontAsk:j1".into(), true)
        );
        // a new chat's own is `default`
        j["kind"] = json!("new");
        assert_eq!(rows(&j)[0].1[0].0, "default");
        // Codex: Sandbox, its own, and full access in the words WPF has
        let mut c = job("queued");
        c["provider"] = json!("codex");
        c["mode"] = json!("danger-full-access");
        let r = rows(&c);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, "Sandbox");
        assert_eq!(
            r.iter()
                .flat_map(|r| r.1.iter().map(|c| c.0.as_str()))
                .collect::<Vec<_>>(),
            ["as it ran", "read-only", "workspace-write", "full access"]
        );
        assert!(r[0].1[3].2);
        // not waiting, no chips; no provider, none but When
        assert!(rows(&job("running")).is_empty() && rows(&job("failed")).is_empty());
        let mut x = job("queued");
        x["provider"] = json!("other");
        assert!(rows(&x).is_empty());
    }

    #[test]
    fn only_a_waiting_prompt_of_words_is_editable() {
        assert!(editable(&job("queued")));
        assert!(!editable(&job("running")) && !editable(&job("done")));
        let mut c = job("queued");
        c["kind"] = json!("continue");
        assert!(!editable(&c));
        let mut r = job("queued");
        r["retryAs"] = json!("continue");
        assert!(!editable(&r));
    }

    /// K25 (D17): Watch while a Claude chat's job runs, Open once its chat
    /// has a transcript and it is not running; neither for a chat with no
    /// session to open (`Show-ChatConsoleDetails`).
    #[test]
    fn open_and_watch_are_offered_where_the_chat_can_be_opened() {
        const GUID: &str = "0a1b2c3d-4e5f-6789-abcd-ef0123456789";
        let labels = |j: &Value, f: &Facts| -> Vec<(String, String)> {
            built(j, f)
                .into_iter()
                .flat_map(|l| l.btns)
                .map(|b| (b.label, b.id))
                .collect()
        };
        let mut j = job("running");
        j["sessionId"] = json!(GUID);
        let there = Facts {
            chat_there: true,
            ..Facts::default()
        };
        // a run is watched, whether or not a transcript is there yet to open
        let w = labels(&j, &Facts::default());
        assert!(w.contains(&("Watch in VS Code".into(), "jobopen:j1".into())));
        assert!(!w.iter().any(|b| b.0 == "Open in VS Code"));
        let w = labels(&j, &there);
        assert!(!w.iter().any(|b| b.0 == "Open in VS Code"), "{w:?}");
        // a job at rest: Open, once the transcript is a file
        let mut d = job("done");
        d["sessionId"] = json!(GUID);
        assert!(
            !labels(&d, &Facts::default())
                .iter()
                .any(|b| b.0.ends_with("in VS Code"))
        );
        assert!(labels(&d, &there).contains(&("Open in VS Code".into(), "jobopen:j1".into())));
        // no folder, a Codex chat, or no session: nothing to open
        for (k, v) in [
            ("cwd", json!("")),
            ("provider", json!("codex")),
            ("sessionId", json!("abc")),
        ] {
            let mut x = d.clone();
            x[k] = v;
            assert!(
                !labels(&x, &there)
                    .iter()
                    .any(|b| b.0.ends_with("in VS Code")),
                "{k}"
            );
        }
    }

    /// K50: a job that ran says its last words in full, the excerpt it kept
    /// where its log says none; one with no result, neither.
    #[test]
    fn the_reply_is_the_runs_last_words_else_the_excerpt() {
        let mut j = job("done");
        let full = Facts {
            reply: "all of the words".into(),
            ..Facts::default()
        };
        let said = |j: &Value, f: &Facts| texts(&built(j, f));
        assert!(!said(&j, &full).contains(&"all of the words".to_string()));
        j["result"] = json!({ "excerpt": "kept words" });
        assert!(said(&j, &Facts::default()).contains(&"kept words".to_string()));
        let l = said(&j, &full);
        assert!(l.contains(&"all of the words".to_string()));
        assert!(!l.contains(&"kept words".to_string()));
    }

    /// The wrapped text follows the window: the column at its narrowest, at its
    /// usual width, and one wide enough for the longest line.
    #[test]
    fn a_narrower_window_wraps_the_reply_into_shorter_lines() {
        assert_eq!(
            (columns(340.0), columns(400.0), columns(900.0), columns(0.0)),
            (44, 54, WIDTH, 20)
        );
        let mut j = job("done");
        j["result"] = json!({ "excerpt": "word ".repeat(40), "stale": true });
        let wrapped: Vec<Line> = build(&j, &Facts::default(), 44, now(), &kst())
            .into_iter()
            .filter(|l| l.tone == "text" || l.tone == "warn")
            .collect();
        assert!(wrapped.len() > 3, "{wrapped:?}");
        for l in wrapped {
            assert!(l.text.chars().map(cols).sum::<usize>() <= 44, "{}", l.text);
        }
    }

    #[test]
    fn the_history_is_its_last_six_rows_as_the_console_writes_them() {
        let mut j = job("done");
        let h: Vec<Value> = (0..9)
            .map(|i| json!({ "at": format!("2026-11-2{i}T01:30:00Z"), "state": "queued", "why": format!("w{i}") }))
            .collect();
        j["history"] = json!(h);
        let l = texts(&built(&j, &Facts::default()));
        let tail: Vec<&String> = l.iter().filter(|t| t.contains("  queued  ")).collect();
        assert_eq!(tail.len(), 6);
        assert_eq!(tail[0], "11-23 10:30  queued  w3");
        assert_eq!(tail[5], "11-28 10:30  queued  w8");
        // no stamp: the two spaces stay
        j["history"] = json!([{ "state": "done", "why": "ok" }]);
        assert!(texts(&built(&j, &Facts::default())).contains(&"  done  ok".to_string()));
    }

    #[test]
    fn a_stale_result_says_to_reload_and_attachments_have_their_line() {
        let mut j = job("done");
        j["result"] = json!({ "stale": true });
        let f = Facts {
            files: "2 files (3 KB): a.png, b.pdf".into(),
            ..Facts::default()
        };
        let l = texts(&built(&j, &f));
        assert!(l.contains(&"2 files (3 KB): a.png, b.pdf".to_string()));
        assert!(
            l.iter()
                .any(|t| t.starts_with("the chat is open in VS Code"))
        );
    }
}
