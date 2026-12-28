// The WPF overlay's rules, ported as they are so the Slint panel decides as
// it did: what a row's chip offers and when it shows, where the chip, the
// card and the bar of buttons go, how a drag of an edge counts rows, what a
// marker and the folded line say - each function named after the
// PowerShell one it ports (the WPF overlay's, unless said). Pure: the
// runtime (app.rs) and the drawing (scene.rs) call them.
//
// PowerShell's own ways are kept where they show: -eq and -in ignore case,
// [Math]::Round and [int] round half to even, a string's length is in UTF-16
// units, and a field is read as Get-ChatField reads it - any case.
// native/vectors/overlay-panel.json pins them (tests/vectors/overlay-panel.ps1);
// the tests below read it.

use crate::clock::{self, Wall};
use crate::talk::count_words;
use chatq_core::board;
use serde_json::{Value, json};

/// The middle dot the overlay joins its words with ($script:ChatqDot).
pub const DOT: &str = "\u{00B7}";
/// $script:ChatqEllipsis.
pub const ELLIPSIS: &str = "\u{2026}";

/// A field as Get-ChatField reads it: an object's property, in any case.
pub fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    let m = v.as_object()?;
    m.get(k).or_else(|| {
        m.iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, x)| x)
    })
}

/// `[string]` of a field.
pub fn s(v: &Value, k: &str) -> String {
    clock::text(get(v, k))
}

/// `[int]` of a field: 0 for none; a number with a fraction rounds half
/// to even, a string reads as a number.
pub fn n(v: &Value, k: &str) -> i64 {
    match get(v, k) {
        Some(Value::Number(x)) => x
            .as_i64()
            .unwrap_or_else(|| x.as_f64().map_or(0, |f| f.round_ties_even() as i64)),
        Some(Value::String(t)) => t
            .trim()
            .parse::<f64>()
            .map_or(0, |f| f.round_ties_even() as i64),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

/// `[double]` of a field.
pub fn f(v: &Value, k: &str) -> f64 {
    match get(v, k) {
        Some(Value::Number(x)) => x.as_f64().unwrap_or(0.0),
        Some(Value::String(t)) => t.trim().parse().unwrap_or(0.0),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => 0.0,
    }
}

/// Whether `if ($Row.x)` holds.
pub fn t(v: &Value, k: &str) -> bool {
    clock::truthy(get(v, k))
}

/// `@(field) | Where-Object { $_ }`: an array's items that hold, or a lone
/// value that does.
pub fn list<'a>(v: &'a Value, k: &str) -> Vec<&'a Value> {
    match get(v, k) {
        Some(Value::Array(a)) => a.iter().filter(|x| clock::truthy(Some(x))).collect(),
        Some(x) if clock::truthy(Some(x)) => vec![x],
        _ => Vec::new(),
    }
}

/// `-eq` between strings: any case.
pub fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (!a.is_ascii() && a.to_lowercase() == b.to_lowercase())
}

/// `-in`.
pub fn is_in(a: &str, set: &[&str]) -> bool {
    set.iter().any(|b| eq(a, b))
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

fn round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// [Format-ChatTitle](src/core.ps1), chatq-core's one copy.
pub use chatq_core::title::format_title;

/// Limit-ChatqText (src/phone-extras.ps1): at most -Max UTF-16 units,
/// never between an emoji's two halves.
pub fn limit_text(text: &str, max: i64, ellipsis: bool) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() as i64 <= max {
        return text.to_string();
    }
    let mut n = if ellipsis { max - 1 } else { max };
    if n > 0 && (0xD800..0xDC00).contains(&u[(n - 1) as usize]) {
        n -= 1;
    }
    let cut = String::from_utf16_lossy(&u[..n.max(0) as usize]);
    if ellipsis {
        format!("{}{ELLIPSIS}", cut.trim_end())
    } else {
        cut
    }
}

/// Format-ChatqAutoTitle (src/auto-continue.ps1).
pub fn auto_title(title: &str, max: i64) -> String {
    if units(title) as i64 <= max {
        return title.to_string();
    }
    limit_text(title, max - 1, false) + ELLIPSIS
}

/// Format-ChatRestartCause (src/host-work.ps1).
pub fn restart_cause(cause: &str) -> &'static str {
    if eq(cause, "oom") {
        "VS Code ran out of memory"
    } else if eq(cause, "crash") {
        "VS Code crashed"
    } else {
        "VS Code restarted"
    }
}

/// Format-ChatqAskHead (src/queue.ps1), from the snapshot's header.ask.
pub fn ask_head(ask: &Value, now_ms: i64, wall: Wall) -> String {
    let count = n(ask, "count");
    let r = n(ask, "restart");
    let at = clock::ask_at(clock::ms_of(get(ask, "resetsAt")), now_ms, wall);
    let limit = if at.is_empty() {
        "limit over".to_string()
    } else {
        format!("limit over at {at}")
    };
    if r <= 0 {
        return limit;
    }
    let went = restart_cause(&s(ask, "cause"));
    if r >= count {
        return went.into();
    }
    format!("{limit}, and {went}")
}

/// Format-ChatqAskCount (src/queue.ps1).
pub fn ask_count(ask: &Value) -> String {
    let count = n(ask, "count");
    let r = n(ask, "restart");
    let who = if r > 0 && r < count { "they" } else { "it" };
    format!(
        "{count} chat{} {who} cut off",
        if count != 1 { "s" } else { "" }
    )
}

/// What the reset ask says over its titles, on the panel and on the desk
/// device alike.
pub fn ask_line(ask: &Value, now_ms: i64, wall: Wall) -> String {
    format!(
        "{} {DOT} {} can continue",
        ask_head(ask, now_ms, wall),
        ask_count(ask)
    )
}

/// Format-ChatqAskLeaveTip (src/queue.ps1).
pub fn ask_leave_tip(ask: &Value) -> &'static str {
    let count = n(ask, "count");
    let r = n(ask, "restart");
    if r <= 0 {
        return "Leave them as they are - their rows stay red; Continue all in the console still continues them";
    }
    if r >= count {
        return "Leave them as they are - a chat a VS Code restart cut off is not offered again, and its row goes";
    }
    "Leave them as they are - the limit's keep their red rows, which Continue all in the console still continues; those a VS Code restart cut off are not offered again, and their rows go"
}

/// Format-ChatOverlayReloadText (src/overlay-data.ps1).
pub fn reload_text(reload: &Value) -> String {
    let mut w = s(reload, "window");
    if w.is_empty() {
        w = "a VS Code window".into();
    }
    let say = s(reload, "say");
    if say.is_empty() {
        format!("{w} needs a reload")
    } else {
        format!("{w} needs a reload - {say}")
    }
}

/// One of the chip's actions (Get-ChatOverlayChipActions).
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: &'static str,
    pub label: String,
    pub tip: String,
    pub disabled: bool,
}

fn action(id: &'static str, label: &str, tip: String) -> Action {
    Action {
        id,
        label: label.into(),
        tip,
        disabled: false,
    }
}

fn is_guid(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Test-ChatOverlayRowOpenable: a Claude chat, by its id, in a folder; or a
/// Codex chat's ended job, whose watch tab is brought forward instead
/// ([row_watch_job]); or another provider's chat open in a terminal
/// ([row_terminal_pids]), which needs no folder.
pub fn row_openable(row: &Value) -> bool {
    row.is_object()
        && is_guid(&s(row, "sessionId"))
        && (!row_terminal_pids(row).is_empty()
            || (eq(&s(row, "provider"), "claude") || !row_watch_job(row).is_empty())
                && !s(row, "cwd").is_empty())
}

/// Another provider's than Claude: a row with no provider is a Claude one.
fn row_other(row: &Value) -> bool {
    let provider = s(row, "provider");
    !provider.is_empty() && !eq(&provider, "claude")
}

/// The processes whose terminal a row's open brings forward: those of another
/// provider's chat open in one. None for a Claude row (its open looks its own
/// up, and may be a VS Code tab), and none where a job's watch tab is what
/// the open brings forward ([row_watch_job]).
pub fn row_terminal_pids(row: &Value) -> Vec<i32> {
    if !row_other(row) || !eq(&s(row, "where"), "terminal") || !row_watch_job(row).is_empty() {
        return Vec::new();
    }
    list(row, "pids")
        .into_iter()
        .filter_map(|p| p.as_i64().and_then(|p| i32::try_from(p).ok()))
        .filter(|p| *p > 0)
        .collect()
}

/// What opening a chat in a terminal does, on its chip and the console's line.
pub const TERMINAL_OPEN_TIP: &str = "Bring the terminal this chat runs in to the front.";

/// Where a Copilot CLI chat is deleted: chatq deletes and archives none.
pub const COPILOT_DELETE_TIP: &str = "Delete it in Copilot CLI with /session delete.";
/// The same for one VS Code runs itself, which has no such command.
pub const VSCODE_DELETE_TIP: &str = "Delete it in VS Code, where it is open.";
/// What a row that [row_in_vscode] says in an open's place.
pub const IN_VSCODE_TIP: &str = "It is open in VS Code.";

/// Another provider's chat open in VS Code with no watch tab to bring
/// forward: nothing here opens it, as no extension takes a chat by its id.
pub fn row_in_vscode(row: &Value) -> bool {
    eq(&s(row, "kind"), "session")
        && row_other(row)
        && eq(&s(row, "where"), "vscode")
        && row_watch_job(row).is_empty()
}

/// A Copilot chat VS Code runs itself (its agent host). A watch tab's row
/// says `vscode` too, of a chat of the CLI's.
pub fn copilot_in_vscode(row: &Value) -> bool {
    eq(&s(row, "where"), "vscode") && !t(row, "tab")
}

/// Where the Copilot chat of `row` is deleted.
pub fn copilot_delete_tip(row: &Value) -> &'static str {
    if copilot_in_vscode(row) {
        VSCODE_DELETE_TIP
    } else {
        COPILOT_DELETE_TIP
    }
}

/// The job whose watch tab a Codex, Antigravity or Copilot CLI chat's row
/// opens, "" for any other row. Such a chat has no Claude transcript to open: its row comes
/// from the watch tab of a job that ended, and carries that job's id as
/// `watchJob`.
pub fn row_watch_job(row: &Value) -> String {
    if row.is_object() && is_in(&s(row, "provider"), &["codex", "antigravity", "copilotcli"]) {
        s(row, "watchJob")
    } else {
        String::new()
    }
}

/// A "(new chat)" row of Character view's quest list (hud::new_key): no chat
/// of the snapshot's, so it has no actions, no details for the host to read,
/// and `row_openable` says no; its card is its one key, NEW CHAT.
pub fn row_new(row: &Value) -> bool {
    row.is_object() && eq(&s(row, "kind"), "newchat")
}

/// A VS Code task's row (collect's `tasks`): no chat, so nothing that is
/// for a chat takes it - no open, delete, archive, read, snooze or continue,
/// no talk and no count. Its own show and stop are App::task_show and
/// App::task_ask.
pub fn row_task(row: &Value) -> bool {
    row.is_object() && eq(&s(row, "kind"), "task")
}

/// A queue held after a task that ended, waiting for Go on or Clear.
pub fn task_held(row: &Value) -> bool {
    row_task(row) && eq(&s(row, "status"), "waiting")
}

/// A task that ended, on the panel until it is read.
pub fn task_ended(row: &Value) -> bool {
    row_task(row) && get(row, "exitCode").is_some_and(|v| !v.is_null())
}

/// Test-ChatOverlayRowDeletable (src/overlay-host.ps1), and no chat of
/// another provider: chatrm deletes a Claude chat's files only, as the
/// console's bin already guards. A row with no provider at all is the
/// oracle's (every real session row has one), so it is not turned away.
// Deferred: DEFERRED.md "The overlay's delete chip: Claude chats only"
pub fn row_deletable(row: &Value) -> bool {
    if row_task(row) {
        return false;
    }
    // a Copilot CLI chat, under Recent too; a queued job of it is chatq's own
    if eq(&s(row, "provider"), "copilotcli") && !eq(&s(row, "kind"), "job") {
        return false;
    }
    if !eq(&s(row, "kind"), "session") {
        return true;
    }
    let provider = s(row, "provider");
    (provider.is_empty() || eq(&provider, "claude"))
        && !is_in(&s(row, "status"), &["busy", "waiting"])
        && !is_in(&s(row, "where"), &["terminal", "run"])
}

/// Whether the unread dot can be marked by hand: a session's, but for a chat
/// in a turn with no dot, since the host clears a busy chat's on its next
/// pass (unread::update_unread). One busy with background work alone has
/// ended its turn: the host counts it idle and keeps its dot.
pub fn row_markable(row: &Value) -> bool {
    eq(&s(row, "kind"), "session")
        && (!eq(&s(row, "status"), "busy")
            || t(row, "unread")
            || get(row, "background").is_some_and(Value::is_object))
}

/// What a VS Code task's words do, on its chip and in its menu.
pub const TASK_GO_TIP: &str = "Start the next task in the queue.";
pub const TASK_CLEAR_TIP: &str = "Empty the queue - none of its tasks runs.";
pub const TASK_SHOW_TIP: &str = "Bring its VS Code window to the front, with the task's terminal.";
pub const TASK_READ_TIP: &str = "Take it off the overlay - it has ended.";
pub const TASK_QUEUE_TIP: &str =
    "Bring the VS Code window to the front with its list of tasks, to pick what runs next.";

/// Get-ChatOverlayChipActions: what the chip offers for a row, left to
/// right.
pub fn chip_actions(row: &Value) -> Vec<Action> {
    if !row.is_object() {
        return Vec::new();
    }
    if row_task(row) {
        let mut out = Vec::new();
        if task_held(row) {
            out.push(action("task-go", "go on", TASK_GO_TIP.into()));
            out.push(action("task-clear", "clear", TASK_CLEAR_TIP.into()));
        }
        out.push(action("open", "open", TASK_SHOW_TIP.into()));
        return out;
    }
    let kind = s(row, "kind");
    // it opens the Queue window and answers nothing (app/permits.rs)
    if eq(&kind, "permit") {
        return vec![action(
            "permit-see",
            "see it",
            "Open the Queue window at this job, to answer it there.".into(),
        )];
    }
    if eq(&kind, "reload") {
        let mut w = s(row, "window");
        if w.is_empty() {
            w = "the VS Code window".into();
        }
        let anyway = eq(&s(row, "state"), "anyway");
        return vec![
            action(
                "reload-go",
                if anyway { "reload anyway" } else { "reload" },
                if anyway {
                    format!(
                        "Reload {w} now, as its Reload anyway does - a chat working there stops."
                    )
                } else {
                    format!("Reload {w} now, as its notice's Reload does.")
                },
            ),
            action(
                "reload-later",
                "later",
                format!("Take this off the overlay - the notice stays in {w}, to answer there."),
            ),
        ];
    }
    if eq(&kind, "ask") {
        let count = n(row, "count");
        let r = n(row, "restart");
        let titles: Vec<String> = list(row, "titles")
            .into_iter()
            .map(|x| clock::text(Some(x)))
            .collect();
        let slots = n(row, "slots").max(1) as u32;
        let go = if r <= 0 {
            format!(
                "Queue \"Continue from where you left off.\" for each of the {count} chats the limit cut off"
            )
        } else if r >= count {
            format!(
                "Queue a continue for each of the {count} chats a VS Code restart cut off, saying what it ended"
            )
        } else {
            format!(
                "Queue a continue for each of the {count} chats the limit or a VS Code restart cut off"
            )
        };
        return vec![
            action(
                "ask-go",
                &format!("continue {count}"),
                format!(
                    "{go}, to go {}: {}",
                    board::go_words(slots, count.max(0) as usize, count.max(0) as usize),
                    titles.join(", ")
                ),
            ),
            action(
                "ask-leave",
                "leave them",
                ask_leave_tip(&json!({ "count": count, "restart": r })).into(),
            ),
        ];
    }
    let mut out = Vec::new();
    let a = get(row, "auto").filter(|x| clock::truthy(Some(x)));
    let none = Value::Null;
    let av = a.unwrap_or(&none);
    let st = s(av, "state");
    let long = s(av, "long");
    let title = auto_title(&s(row, "title"), 40);
    let ov = a.is_some() && eq(&s(av, "cutWhy"), "overloaded");
    let lead = if long.is_empty() {
        String::new()
    } else {
        format!("{long}. ")
    };
    if a.is_some() && is_in(&st, &["armed", "due"]) {
        out.push(action(
            "dont",
            "don't continue",
            if ov {
                format!(
                    "{lead}Don't send \"continue\" to this chat for this 529. The next time it is cut off, it is continued again - chatq '{title}' -AutoContinue never stops that."
                )
            } else {
                format!(
                    "{lead}Don't send \"continue\" to this chat after this reset. The next time the limit cuts it off, it is continued again - chatq '{title}' -AutoContinue never stops that."
                )
            },
        ));
    } else if a.is_some()
        && is_in(
            &st,
            &[
                "off", "never", "declined", "failed", "stopped", "far", "late", "ready",
            ],
        )
    {
        out.push(action(
            "continue",
            "continue",
            format!(
                "{lead}Queue \"Continue from where you left off.\" for this chat - it goes when {}.",
                if ov { "Claude is back" } else { "the limit is over" }
            ),
        ));
    }
    if row_openable(row) {
        let job = get(row, "job").filter(|x| clock::truthy(Some(x)));
        if !row_terminal_pids(row).is_empty() {
            out.push(action("open", "open", TERMINAL_OPEN_TIP.into()));
        } else if job.is_some_and(|j| eq(&s(j, "state"), "running")) {
            out.push(action(
                "open",
                "watch",
                "A queued prompt is running in this chat - watch it live in its VS Code window."
                    .into(),
            ));
        } else if !row_watch_job(row).is_empty() {
            out.push(action(
                "open",
                "watch",
                "Bring forward the watch tab of this chat's last job in its VS Code window.".into(),
            ));
        } else {
            out.push(action(
                "open",
                "open",
                "Open this chat as a tab in its VS Code window - or bring forward the tab already showing it."
                    .into(),
            ));
        }
        if row_deletable(row) {
            out.push(action(
                "delete",
                "delete",
                "Delete this chat, as chatrm does - click once more to be sure.".into(),
            ));
        } else {
            let why = if eq(&s(row, "provider"), "claude") {
                "Not while this chat works or waits on you, or while a terminal or a queued prompt has it open."
            } else if eq(&s(row, "provider"), "copilotcli") {
                copilot_delete_tip(row)
            } else {
                "Only a Claude chat is deleted - chatrm has no other."
            };
            out.push(Action {
                disabled: true,
                ..action("delete", "delete", why.into())
            });
        }
    }
    out
}

/// One answer a row's card offers, as a reply not yet sent (card::replies).
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// the chip_actions id it answers with (chip::answer)
    pub id: &'static str,
    pub text: String,
    /// the continue is queued already: this one says so, and takes no click
    pub queued: bool,
    /// a queued one's send time as the row's auto has it ("10:31"), or ''
    /// when that is no clock time ("next", "after #3", a 529's wait)
    pub at: String,
    /// what it does, said on a rest; '' for a chat's, whose card says it
    pub tip: String,
}

/// What a row's card offers to answer: the ask's, a reload's and a held
/// task queue's words of chip_actions, and a cut-off chat's by its state.
/// The chip draws none of them. A chat's continue
/// already queued (armed, due) shows as the choice made, with "Don't
/// continue" under it to take it back; a chat that can be continued has the
/// one reply. The prompt is the one a continue queues
/// (jobrow::continue_chats).
pub fn card_replies(row: &Value) -> Vec<Reply> {
    let kind = s(row, "kind");
    if is_in(&kind, &["ask", "reload", "task", "permit"]) {
        return chip_actions(row)
            .into_iter()
            .filter(|a| a.id != "open")
            .map(|a| Reply {
                id: a.id,
                text: a.label[..1].to_uppercase() + &a.label[1..],
                queued: false,
                at: String::new(),
                tip: a.tip,
            })
            .collect();
    }
    // "cutoff" is a cut-off chat open in no VS Code window (collect/rows.rs)
    if !is_in(&kind, &["session", "cutoff"]) {
        return Vec::new();
    }
    let acts = chip_actions(row);
    let text = chatq_core::jobstore::CONTINUE_TEXT.to_string();
    if acts.iter().any(|a| a.id == "dont") {
        let at = s(row.get("auto").unwrap_or(&Value::Null), "at");
        let clock = at.contains(':') && at.chars().any(|c| c.is_ascii_digit());
        vec![
            Reply {
                id: "continue",
                text,
                queued: true,
                at: if clock { at } else { String::new() },
                tip: String::new(),
            },
            Reply {
                id: "dont",
                text: "Don't continue".into(),
                queued: false,
                at: String::new(),
                tip: String::new(),
            },
        ]
    } else if acts.iter().any(|a| a.id == "continue") {
        vec![Reply {
            id: "continue",
            text,
            queued: false,
            at: String::new(),
            tip: String::new(),
        }]
    } else {
        Vec::new()
    }
}

/// Test-ChatOverlayChipPressCounts, with Get-ChatConsoleSince's wrap.
pub fn press_counts(shown_tick: Option<i64>, press_tick: i64, ms: i64) -> bool {
    let Some(shown) = shown_tick else {
        return false;
    };
    let mut d = press_tick - shown;
    if d < 0 {
        d += 4_294_967_296;
    }
    d >= ms && d < 2_147_483_648
}

/// How long the chip and its hover card stay up once the pointer has left
/// the row, the chip and the card (and is over no other row): the pointer
/// that strays between them, or comes back within it, finds the card still
/// open - not shut and asked for again. The WPF overlay's was 300 ms, which
/// is still what the shared vectors (vectors/overlay-panel.json) pass.
pub const CARD_GRACE_MS: f64 = 500.0;

/// Get-ChatOverlayChipTarget: which row the chip shows
/// for, '' for none. A shown chip is kept `grace_ms` after the pointer left
/// (CARD_GRACE_MS).
#[allow(clippy::too_many_arguments)]
pub fn chip_target(
    shown: &str,
    under: &str,
    rested_ms: f64,
    on_chip: bool,
    since_over_ms: f64,
    down: bool,
    blocked: bool,
    spent: &str,
    delay_ms: f64,
    grace_ms: f64,
) -> String {
    if blocked {
        return String::new();
    }
    if !shown.is_empty() {
        if on_chip || eq(under, shown) {
            return shown.into();
        }
        if !under.is_empty() {
            return String::new();
        }
        if since_over_ms < grace_ms {
            return shown.into();
        }
        return String::new();
    }
    if !under.is_empty() && !eq(under, spent) && !down && rested_ms >= delay_ms {
        return under.into();
    }
    String::new()
}

/// The chip's bookkeeping between pointer checks (the host's Chip* keys).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChipState {
    pub under: String,
    pub under_at: Option<i64>,
    pub last_pos: String,
    /// the row the chip shows for, '' for none
    pub key: String,
    pub over_at: Option<i64>,
    pub spent: String,
    pub armed: bool,
}

/// Step-ChatOverlayChipState: one pointer check's bookkeeping.
pub fn step(st: &mut ChipState, under: &str, pos: &str, on_chip: bool, now: i64) {
    let moved = !eq(pos, &st.last_pos);
    if !eq(under, &st.under) {
        st.under = under.into();
        st.under_at = (!under.is_empty() && moved).then_some(now);
    } else if !under.is_empty() && st.under_at.is_none() && moved {
        st.under_at = Some(now);
    }
    st.last_pos = pos.into();
    if !st.key.is_empty() && (on_chip || eq(under, &st.key)) {
        st.over_at = Some(now);
    }
    if !st.spent.is_empty() && !eq(under, &st.spent) {
        st.spent.clear();
    }
    if !st.key.is_empty() && !on_chip {
        st.armed = true;
    }
}

/// A rect in screen pixels: x, y, width, height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    /// Test-ChatOverlayPointerIn.
    pub fn holds(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Test-ChatOverlayCardLeft: the panel's roomier side - the one with more of
/// its screen, the left on a tie. The chip's words go there
/// ([chip_layout]); the card's side is [card_left].
pub fn room_left(panel: Rect, screen: Rect) -> bool {
    (panel.x - screen.x) >= (screen.right() - panel.right())
}

/// The card on the panel's left: only where it does not fit on the right,
/// `width` wide, `gap` off the panel and past what the chip takes of that
/// side (`push`, left and right). Where it fits on neither, the roomier side.
pub fn card_left(panel: Rect, screen: Rect, width: i32, gap: i32, push: (i32, i32)) -> bool {
    if panel.right() + gap + push.1 + width <= screen.right() {
        return false;
    }
    panel.x - gap - push.0 - width >= screen.x || room_left(panel, screen)
}

/// Get-ChatOverlayChipLayout's answer: the chip window's corner and each
/// part's offset in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChipAt {
    pub x: i32,
    pub y: i32,
    pub icons_at: Option<(i32, i32)>,
    pub words_at: Option<(i32, i32)>,
    pub name_at: Option<(i32, i32)>,
    pub left: bool,
    pub out: i32,
}

/// Get-ChatOverlayChipLayout: where the chip's parts go.
#[allow(clippy::too_many_arguments)]
pub fn chip_layout(
    row: Rect,
    line: Rect,
    icons: (i32, i32),
    words: (i32, i32),
    screen: Rect,
    name: &[Rect],
    panel: Option<Rect>,
    gap: i32,
    words_x: Option<i32>,
) -> Option<ChipAt> {
    let panel = panel.unwrap_or(row);
    let left = room_left(panel, screen);
    // (x, y, w, h, which): 0 name, 1 icons, 2 words
    let mut parts: Vec<(i32, i32, i32, i32, u8)> = Vec::new();
    let nr: Vec<&Rect> = name.iter().filter(|r| r.w > 0).collect();
    if !nr.is_empty() {
        let nx = nr.iter().map(|r| r.x).min().unwrap();
        let ny = nr.iter().map(|r| r.y).min().unwrap();
        let rx = nr.iter().map(|r| r.right()).max().unwrap();
        let by = nr.iter().map(|r| r.bottom()).max().unwrap();
        parts.push((nx, ny, rx - nx, by - ny, 0));
    }
    if icons.0 > 0 {
        let right = if nr.is_empty() {
            row.right()
        } else {
            parts[0].0 + parts[0].2
        };
        parts.push((
            right - gap - icons.0,
            row.y + round(f64::from(row.h - icons.1) / 2.0) as i32,
            icons.0,
            icons.1,
            1,
        ));
    }
    let mut out = 0;
    if words.0 > 0 {
        let x = words_x.unwrap_or(if left {
            panel.x - gap - words.0
        } else {
            panel.right() + gap
        });
        parts.push((
            x,
            line.y + round(f64::from(line.h - words.1) / 2.0) as i32,
            words.0,
            words.1,
            2,
        ));
        out = if words_x.is_none() {
            gap + words.0
        } else if left {
            0
        } else {
            (x + words.0 - panel.right()).max(0)
        };
    }
    if left && let Some(ic) = parts.iter().find(|p| p.4 == 1) {
        out = out.max(panel.x - ic.0);
    }
    if parts.is_empty() {
        return None;
    }
    let x = screen.x.max(parts.iter().map(|p| p.0).min().unwrap());
    let y = screen.y.max(parts.iter().map(|p| p.1).min().unwrap());
    let mut at = ChipAt {
        x,
        y,
        left,
        out,
        ..ChipAt::default()
    };
    for p in &parts {
        let off = Some((p.0 - x, p.1 - y));
        match p.4 {
            0 => at.name_at = off,
            1 => at.icons_at = off,
            _ => at.words_at = off,
        }
    }
    Some(at)
}

/// Get-ChatOverlayCardPlacement's answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CardAt {
    pub x: i32,
    pub y: i32,
    pub left: bool,
}

/// Get-ChatOverlayCardPlacement: the card beside the panel, level with its
/// row or its usage gauge - on its right where it fits, else its left
/// (card_left). `push` is how far the chip's words reach past the panel's
/// left and right: the card goes past them, on their side only.
pub fn card_placement(
    panel: Rect,
    row: Rect,
    size: (i32, i32),
    screen: Rect,
    gap: i32,
    push: (i32, i32),
) -> CardAt {
    let left = card_left(panel, screen, size.0, gap, push);
    let x = if left {
        panel.x - gap - push.0 - size.0
    } else {
        panel.right() + gap + push.1
    };
    let x = screen.x.max(x.min(screen.right() - size.0));
    let y = screen.y.max(row.y.min(screen.bottom() - size.1));
    CardAt { x, y, left }
}

/// card_placement for a card that may reach `pull` pixels, left and right,
/// back toward the panel over the clear space its window has beside the
/// marks (Character view's stage: the margin right of its marks, and the
/// room left of the character's art). Whether it fits on a side is asked
/// with that side's pull taken, so a card that needs it is not sent to the
/// other: the right is asked first, as in card_placement. A side where the
/// chip's words are (`push`), which a pulled card would run over, goes
/// unpulled.
pub fn card_placement_pulled(
    panel: Rect,
    row: Rect,
    size: (i32, i32),
    screen: Rect,
    gap: i32,
    push: (i32, i32),
    pull: (i32, i32),
) -> CardAt {
    let plain = || card_placement(panel, row, size, screen, gap, push);
    let (left, right) = pull;
    // what the right gives when it is asked with its pull taken: it fits
    // there, or (the left not being asked yet) it overhangs there
    let mut right_at = None;
    if push.1 == 0 && right > 0 {
        let at = card_placement(panel, row, size, screen, gap - right, push);
        if !at.left {
            if panel.right() + gap - right + size.0 <= screen.right() {
                return at;
            }
            right_at = Some(at);
        }
    }
    let settle = || right_at.unwrap_or_else(plain);
    if push.0 != 0 || left <= 0 || panel.right() + gap + push.1 + size.0 <= screen.right() {
        return settle();
    }
    // not on the right: the left, with its pull taken (card_left's test of
    // that side - the roomier side where it fits on none)
    let x = panel.x - (gap - left) - size.0;
    if !(x >= screen.x || room_left(panel, screen)) {
        return settle();
    }
    CardAt {
        x: screen.x.max(x.min(screen.right() - size.0)),
        y: screen.y.max(row.y.min(screen.bottom() - size.1)),
        left: true,
    }
}

/// $script:ChatOverlayCardWidth, Tail, Gap.
pub const CARD_WIDTH: f64 = 280.0;
pub const CARD_TAIL: f64 = 7.0;
pub const CARD_GAP: i32 = 5;

fn num(v: f64) -> String {
    // a path's numbers, short and exact enough
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// Set-ChatOverlayCardShape: the card's outline - its rounded body and the
/// tail from the side that faces the panel, tip `tip` units along it - as
/// one path: WPF drew the union of the two, whose outline this traces, the
/// tail's two sides from where they cross the body's edge. Returns the
/// path and the tip as drawn; None for no height.
pub fn card_shape(left: bool, tip: f64, height: f64) -> Option<(String, f64)> {
    if height <= 0.0 {
        return None;
    }
    let (w, tl, rad, half) = (CARD_WIDTH, CARD_TAIL, 8.0, 6.0);
    // the tail's base is 2 units inside the body: its sides cross the
    // body's edge 2/9 of the way to the tip
    let hw = half * tl / (tl + 2.0);
    let arc = |x: f64, y: f64| format!("A {r} {r} 0 0 1 {} {}", num(x), num(y), r = num(rad));
    let y = if height < 2.0 * (rad + half) {
        height / 2.0
    } else {
        (rad + half).max(tip.min(height - rad - half))
    }
    .round_ties_even();
    let x0 = if left { 0.0 } else { tl };
    let (l, r, t, b) = (x0 + 0.5, x0 + w - 0.5, 0.5, height - 0.5);
    let tipx = if left { w + tl - 0.5 } else { 0.5 };
    let mut p = format!(
        "M {} {} H {} {} ",
        num(l + rad),
        num(t),
        num(r - rad),
        arc(r, t + rad)
    );
    if left {
        p += &format!(
            "V {} L {} {} L {} {} ",
            num(y - hw),
            num(tipx),
            num(y),
            num(r),
            num(y + hw)
        );
    }
    p += &format!(
        "V {} {} H {} {} ",
        num(b - rad),
        arc(r - rad, b),
        num(l + rad),
        arc(l, b - rad)
    );
    if !left {
        p += &format!(
            "V {} L {} {} L {} {} ",
            num(y + hw),
            num(tipx),
            num(y),
            num(l),
            num(y - hw)
        );
    }
    p += &format!("V {} {} Z", num(t + rad), arc(l + rad, t));
    Some((p, y))
}

/// Get-ChatOverlayControlsPlacement's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CtlAt {
    pub x: i32,
    pub y: i32,
    pub below: bool,
    pub left: bool,
}

/// Get-ChatOverlayControlsPlacement: the bar of buttons in the panel's top
/// strip. The settings box that sat over or under it is gone: the only
/// caller passes no box (bx 0, gap 0), and the vector stays.
#[allow(clippy::too_many_arguments)]
pub fn controls_placement(
    panel: Rect,
    size: (i32, i32),
    screen: Rect,
    gap: i32,
    prefer_below: bool,
    bar: i32,
    bx: i32,
    inset: i32,
    indent: i32,
) -> CtlAt {
    let top = panel.y + inset;
    let room_above = panel.y - gap - screen.y;
    let room_below = screen.bottom() - (top + bar + gap);
    let fits_above = room_above >= bx;
    let fits_below = room_below >= bx;
    let below = if !fits_above && !fits_below {
        room_below > room_above
    } else if prefer_below {
        fits_below
    } else {
        !fits_above
    };
    let y = if !below && bx > 0 {
        panel.y - gap - bx
    } else {
        top
    };
    let mut x = panel.right() - indent - size.0;
    let mut left = false;
    if x < screen.x {
        x = panel.x + indent;
        left = true;
    }
    CtlAt { x, y, below, left }
}

/// Get-ChatOverlayControlsShown: whether the edges show.
// Deferred: DEFERRED.md "The panel's edges come only after a rest"
pub fn controls_shown(
    shown: bool,
    on_panel: bool,
    on_controls: bool,
    dragging: bool,
    down: bool,
    rested_ms: f64,
    since_over_ms: f64,
) -> bool {
    if dragging {
        return true;
    }
    if !shown {
        return !down && (on_panel || on_controls) && rested_ms >= 350.0;
    }
    on_panel || on_controls || down || since_over_ms < 700.0
}

/// Get-ChatOverlayResize's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    pub rows: i64,
    pub recent: i64,
    pub steps: i64,
    pub recent_steps: i64,
    pub grow: f64,
}

/// What a drag of an edge asks for (Get-ChatOverlayResize's parameters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub rows: i64,
    pub dy: f64,
    pub row_height: f64,
    pub scale: f64,
    pub collapsed: bool,
    pub kept: i64,
    /// 's' the foot, 'n' the top
    pub top: bool,
    pub open: i64,
    pub recent_drawn: i64,
    pub recent_pool: i64,
    pub recent_kept: i64,
    pub recent_height: f64,
    pub head_height: f64,
}

impl Default for Drag {
    fn default() -> Self {
        Drag {
            rows: 1,
            dy: 0.0,
            row_height: 0.0,
            scale: 1.0,
            collapsed: false,
            kept: 0,
            top: false,
            open: 30,
            recent_drawn: 0,
            recent_pool: 0,
            recent_kept: -1,
            recent_height: 0.0,
            head_height: 0.0,
        }
    }
}

/// Get-ChatOverlayResize: the rows, then the Recent lines, a drag of an
/// edge comes to.
// Deferred: DEFERRED.md "The top edge's cap a little generous"
pub fn resize(d: &Drag) -> Resize {
    let scale = if d.scale <= 0.0 { 1.0 } else { d.scale };
    let rh = if d.row_height > 0.0 {
        d.row_height
    } else {
        42.0 * scale
    };
    let lh = if d.recent_height > 0.0 {
        d.recent_height
    } else {
        20.0 * scale
    };
    let down = if d.collapsed {
        0.0
    } else if d.top {
        -d.dy
    } else {
        d.dy
    };
    let hidden = (d.open.min(30) - d.rows).max(0);
    let have = (d.recent_pool.min(20) - d.recent_drawn).max(0);
    let (mut steps, mut lines) = (0i64, 0i64);
    if down > 0.0 {
        steps = hidden.min((down / rh).trunc() as i64);
        if steps == hidden {
            lines = have.min(((down - hidden as f64 * rh) / lh).trunc() as i64);
        }
    } else if down < 0.0 {
        lines = -(d.recent_drawn.min((-down / lh).trunc() as i64));
        if -lines == d.recent_drawn {
            steps = -((d.rows.min(d.open) - 1)
                .max(0)
                .min(((-down - d.recent_drawn as f64 * lh) / rh).trunc() as i64));
        }
    }
    let mut rows = (d.rows + steps).clamp(1, 30);
    if d.kept > 0 {
        if steps == 0 {
            rows = d.kept;
        } else if steps > 0 {
            rows = rows.max(d.kept);
        }
    }
    let mut recent = (d.recent_drawn + lines).clamp(0, 20);
    if d.recent_kept >= 0 {
        if lines == 0 {
            recent = d.recent_kept;
        } else if lines > 0 {
            recent = recent.max(d.recent_kept);
        }
    }
    let head = if d.recent_drawn == 0 && lines > 0 {
        d.head_height
    } else if d.recent_drawn > 0 && d.recent_drawn + lines == 0 {
        -d.head_height
    } else {
        0.0
    };
    Resize {
        rows,
        recent,
        steps,
        recent_steps: lines,
        grow: (steps as f64 * rh + lines as f64 * lh + head) / scale,
    }
}

/// Get-ChatOverlayHeightCap: the panel's MaxHeight in units - down to the
/// working area's foot from its top, or, `bottom` held (a drag of the top
/// edge), up from there to the area's top - never under `floor`.
pub fn height_cap(top: i32, area: Rect, scale: f64, floor: f64, bottom: Option<i32>) -> f64 {
    let scale = if scale <= 0.0 { 1.0 } else { scale };
    let room = match bottom {
        Some(b) => (f64::from(b - area.y) / scale).floor(),
        None => (f64::from(area.bottom() - top) / scale).floor(),
    };
    floor.ceil().max(room)
}

/// Get-ChatOverlayPlacement: where it was left while a 48 x 24 corner of
/// it shows on some screen, else the main screen's top right.
pub fn placement(
    at: Option<(i32, i32)>,
    w: i32,
    h: i32,
    screens: &[(Rect, bool)],
) -> (i32, i32, bool) {
    if let Some((x, y)) = at {
        for (s, _) in screens {
            let vw = (x + w).min(s.right()) - x.max(s.x);
            let vh = (y + h).min(s.bottom()) - y.max(s.y);
            if vw >= 48 && vh >= 24 {
                return (x, y, false);
            }
        }
    }
    let p = screens
        .iter()
        .find(|(_, primary)| *primary)
        .or(screens.first());
    match p {
        None => (0, 0, true),
        Some((p, _)) => (p.right() - w - 16, p.y + 16, true),
    }
}

/// (x, y) moved just enough that a `w` x `h` box there sits inside
/// `area`; a box bigger than the area keeps its top left in.
pub fn inside(x: i32, y: i32, w: i32, h: i32, area: Rect) -> (i32, i32) {
    (
        x.min(area.right() - w).max(area.x),
        y.min(area.bottom() - h).max(area.y),
    )
}

/// Get-ChatOverlayEdgesRect.
pub fn edges_rect(panel: Rect, out: i32) -> Rect {
    Rect::new(
        panel.x - out,
        panel.y - out,
        panel.w + 2 * out,
        panel.h + 2 * out,
    )
}

/// The notes' strip (notes.rs) beside the panel: its left edge on the
/// panel's, `gap` above the panel's top edge; where that is off the screen,
/// `gap` under its bottom edge; where neither fits, the side with more room,
/// moved inside the screen.
pub fn notes_placement(panel: Rect, size: (i32, i32), screen: Rect, gap: i32) -> (i32, i32) {
    let above = panel.y - gap - size.1;
    let below = panel.bottom() + gap;
    let y = if above >= screen.y {
        above
    } else if below + size.1 <= screen.bottom() {
        below
    } else if panel.y - screen.y >= screen.bottom() - panel.bottom() {
        above
    } else {
        below
    };
    inside(panel.x, y, size.0, size.1, screen)
}

/// Get-ChatOverlayRaisePlan: by folder or by name, seconds to look again,
/// and the code whose words are said once in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaisePlan {
    pub by_name: bool,
    pub seconds: i64,
    pub words: i64,
}

pub fn raise_plan(code: i64) -> Option<RaisePlan> {
    let p = |by_name, seconds, words| {
        Some(RaisePlan {
            by_name,
            seconds,
            words,
        })
    };
    match code {
        0 | 10 | 16 | 21 => p(false, 5, code),
        40 | 41 => p(false, 0, 0),
        42 | 43 => p(false, 0, 21),
        25 => p(true, 0, 0),
        26 => p(true, 0, 21),
        _ => None,
    }
}

fn ends_ci(s: &str, tail: &str) -> bool {
    s.len() >= tail.len()
        && s.is_char_boundary(s.len() - tail.len())
        && eq(&s[s.len() - tail.len()..], tail)
}

/// `-replace '\s+-\s+Visual Studio Code( - Insiders)?(\s*\[[^\]]*\])?\s*$', ''`.
fn strip_code_name(title: &str) -> String {
    let mut s = title.trim_end();
    if s.ends_with(']')
        && let Some(open) = s.rfind('[')
        && !s[open + 1..s.len() - 1].contains(']')
    {
        s = s[..open].trim_end();
    }
    let rest = if ends_ci(s, "Visual Studio Code - Insiders") {
        &s[..s.len() - "Visual Studio Code - Insiders".len()]
    } else if ends_ci(s, "Visual Studio Code") {
        &s[..s.len() - "Visual Studio Code".len()]
    } else {
        return title.to_string();
    };
    // \s+-\s+ before it
    let r = rest.trim_end();
    if r.len() == rest.len() || !r.ends_with('-') {
        return title.to_string();
    }
    let before = &r[..r.len() - 1];
    let head = before.trim_end();
    if head.len() == before.len() {
        return title.to_string();
    }
    head.to_string()
}

/// Test-ChatWindowTitleOn (src/live-chats.ps1): a VS Code window's title
/// names `root` last before VS Code's own name, or before a profile's.
pub fn title_on(title: &str, root: &str, profiles: &[String]) -> bool {
    if root.is_empty() {
        return false;
    }
    let s = strip_code_name(title).trim().to_string();
    let mut cut = vec![s.clone()];
    for p in profiles.iter().filter(|p| !p.is_empty()) {
        if ends_ci(&s, &format!(" - {p}")) {
            cut.push(s[..s.len() - p.len() - 3].to_string());
        }
    }
    cut.iter()
        .any(|c| eq(c, root) || ends_ci(c, &format!(" - {root}")))
}

/// Test-ChatWindowExact (src/live-chats.ps1): is a VS Code window open on
/// exactly this folder, told from the windows' titles. A proxy all the same:
/// a multi-root window or a title of one's own can hide the folder.
// Deferred: DEFERRED.md "A busy judgement per window"
pub fn window_exact(cwd: &str, windows: &[(isize, String)], profiles: &[String]) -> bool {
    let t = cwd.trim_end_matches(['\\', '/']);
    let leaf = t.rsplit(['\\', '/']).next().unwrap_or("");
    // Split-Path -Leaf gives no leaf for a drive ("C:" once trimmed) or a
    // share's root (\\server\share), where the last part is no folder
    let b = t.as_bytes();
    let drive = b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let share = t.starts_with(r"\\") && t[2..].split('\\').count() == 2;
    !leaf.is_empty()
        && !drive
        && !share
        && windows
            .iter()
            .any(|(_, title)| title_on(title, leaf, profiles))
}

/// Select-ChatCodeWindow (src/live-chats.ps1): the one window for a chat,
/// by its folder's name or by the name its tab file gives; None for none
/// or more than one.
pub fn select_window(
    cwd: &str,
    windows: &[(isize, String)],
    profiles: &[String],
    name: &str,
) -> Option<isize> {
    let roots: Vec<String> = if !name.is_empty() {
        vec![format!("{name} (Workspace)"), name.to_string()]
    } else {
        let t = cwd.trim_end_matches(['\\', '/']);
        let leaf = t.rsplit(['\\', '/']).next().unwrap_or("");
        if leaf.is_empty() {
            Vec::new()
        } else {
            vec![leaf.to_string()]
        }
    };
    if roots.is_empty() {
        return None;
    }
    let hits: Vec<isize> = windows
        .iter()
        .filter(|(h, _)| *h != 0)
        .filter(|(_, title)| roots.iter().any(|r| title_on(title, r, profiles)))
        .map(|(h, _)| *h)
        .collect();
    (hits.len() == 1).then(|| hits[0])
}

/// ConvertFrom-ChatOverlayHotkey (src/overlay.ps1): RegisterHotKey's
/// modifiers and key; None for none; Err with the words it throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
    pub text: String,
}

pub fn parse_hotkey(text: &str) -> Result<Option<Hotkey>, String> {
    let t = text.trim();
    if t.is_empty() || eq(t, "none") {
        return Ok(None);
    }
    let (mut mods, mut vk) = (0u32, None);
    for p in t.split('+').map(str::trim) {
        let l = p.to_ascii_lowercase();
        if l == "ctrl" || l == "control" {
            mods |= 2;
        } else if l == "alt" {
            mods |= 1;
        } else if l == "shift" {
            mods |= 4;
        } else if l == "win" || l == "windows" {
            mods |= 8;
        } else if let Some(k) = l
            .strip_prefix('f')
            .filter(|d| {
                !d.is_empty()
                    && d.len() <= 2
                    && d.bytes().all(|b| b.is_ascii_digit())
                    && !d.starts_with('0')
            })
            .and_then(|d| d.parse::<u32>().ok())
            .filter(|k| (1..=24).contains(k))
        {
            vk = Some(0x6F + k);
        } else if l.len() == 1 && l.as_bytes()[0].is_ascii_lowercase() {
            vk = Some(u32::from(l.as_bytes()[0].to_ascii_uppercase()));
        } else if l.len() == 1 && l.as_bytes()[0].is_ascii_digit() {
            vk = Some(0x30 + u32::from(l.as_bytes()[0] - b'0'));
        } else {
            return Err(format!(
                "cannot read '{p}' in hotkey '{t}' - use e.g. Ctrl+Alt+Shift+O, Ctrl+Win+F9 or none"
            ));
        }
    }
    let Some(vk) = vk else {
        return Err(format!("hotkey '{t}' names no key - e.g. Ctrl+Alt+Shift+O"));
    };
    if mods == 0 {
        return Err(format!(
            "hotkey '{t}' needs Ctrl, Alt, Shift or Win with the key"
        ));
    }
    Ok(Some(Hotkey {
        mods,
        vk,
        text: t.to_string(),
    }))
}

/// Get-ChatOverlayRowClock (src/overlay-data.ps1): what a row's clock
/// counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockSpec {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub hold: bool,
    pub live: bool,
}

/// A chat at work that has gone quiet, the row's `quiet` key
/// ([chatq_overlay_collect::quiet]).
pub struct Quiet {
    /// the last thing that happened, epoch ms
    pub since: i64,
    /// the call it has open, as the card's foot says it; "" with none
    pub call: String,
    /// when that call began
    pub at: Option<i64>,
}

pub fn quiet(row: &Value) -> Option<Quiet> {
    let q = get(row, "quiet").filter(|q| q.is_object())?;
    Some(Quiet {
        since: get(q, "since").and_then(Value::as_i64)?,
        call: s(q, "call"),
        at: get(q, "at").and_then(Value::as_i64),
    })
}

/// `QUIET 14m`, the panel's own age words, moving by the minute.
pub fn quiet_words(q: &Quiet, now_ms: i64) -> String {
    format!(
        "QUIET {}",
        chatq_overlay_collect::words::chat_age(now_ms - q.since)
    )
}

pub fn row_clock(row: &Value) -> ClockSpec {
    let st = s(row, "status");
    let ms = |k: &str| {
        get(row, k)
            .filter(|x| clock::truthy(Some(x)))
            .and_then(|x| clock::ms_of(Some(x)))
    };
    let mut from = ms("since");
    let mut to = None;
    if eq(&st, "queued") {
        from = None;
        to = ms("sendAt");
    } else if eq(&st, "cutoff") {
        to = ms("resetsAt");
    }
    ClockSpec {
        from,
        to,
        hold: eq(&st, "queued"),
        live: false,
    }
}

/// Format-ChatOverlayRowClock (src/overlay-data.ps1): a row clock's five
/// characters at `now_ms`.
pub fn format_row_clock(spec: &ClockSpec, now_ms: i64) -> String {
    let (down, ms) = match spec.to {
        Some(to) if to > now_ms => (true, to - now_ms),
        _ => match spec.from {
            Some(from) if !spec.hold => (false, now_ms - from),
            _ => return "--:--".into(),
        },
    };
    let sec = ms.max(0) / 1000;
    let (hi, lo, sep) = if spec.live && sec < 3600 {
        (sec / 60, sec % 60, ':')
    } else {
        let min = if down { (sec + 59) / 60 } else { sec / 60 };
        if min < 1440 {
            (min / 60, min % 60, 'h')
        } else {
            let hrs = min / 60;
            ((hrs / 24).min(99), hrs % 24, 'd')
        }
    };
    let head = if hi >= 10 {
        format!("{hi:02}")
    } else if down {
        format!("-{hi}")
    } else {
        format!(" {hi}")
    };
    format!("{head}{sep}{lo:02}")
}

/// Get-ChatOverlayRowWords: what a row says past its tile.
pub fn row_words(row: &Value) -> String {
    if eq(&s(row, "kind"), "recent") {
        return s(row, "stateText");
    }
    let mut w = s(row, "stateWords");
    if w.is_empty() {
        w = s(row, "stateText");
    }
    let plain = ["idle", "working", "running", "needs you"];
    if is_in(&w, &plain) {
        return String::new();
    }
    let sep = format!(" {DOT} ");
    if let Some(i) = w.rfind(&sep)
        && i > 0
        && is_in(&w[i + sep.len()..], &plain)
    {
        return w[..i].to_string();
    }
    w
}

/// Get-ChatOverlayCardWords: a chat's words for its card, unless the
/// card's state line (`what`) says them already.
pub fn card_words(row: &Value, what: &str) -> String {
    if eq(&s(row, "kind"), "recent") {
        return String::new();
    }
    let w = row_words(row);
    if w.is_empty() || (!what.is_empty() && (w.contains(what) || what.contains(&w))) {
        return String::new();
    }
    w
}

/// The percent of a chat's context left before its ceiling, floored, and
/// the tone it takes: `warning` at 30 or less, `critical` at 10 or less, else
/// none. None with no ceiling, where no percent is honest.
pub fn context_left(row: &Value) -> Option<(i64, Option<&'static str>)> {
    let c = get(row, "ctx")?;
    let used = get(c, "used")?.as_i64()?;
    let ceiling = get(c, "ceiling")?.as_i64().filter(|&n| n > 0)?;
    // a turn overshoots the ceiling: none left, not less than none
    let left = ((ceiling - used).max(0) * 100 / ceiling).min(100);
    let tone = match left {
        ..=10 => Some("critical"),
        11..=30 => Some("warning"),
        _ => None,
    };
    Some((left, tone))
}

/// row["branch"] apart: the branch's name, or the commit's 7 hex digits with
/// true for a detached HEAD; None with no branch. The collector writes the
/// words (context.rs branch_words), which -Print and the phone's board keep.
pub fn branch_parts(row: &Value) -> Option<(String, bool)> {
    let words = s(row, "branch");
    if words.is_empty() {
        return None;
    }
    Some(match words.strip_prefix("detached at ") {
        Some(hex) => (hex.to_string(), true),
        None => (
            words.strip_prefix("branch ").unwrap_or(&words).to_string(),
            false,
        ),
    })
}

/// A chat's context as its card's marks say it (context_words says it in
/// words, for the tooltip).
pub struct ContextFigures {
    /// the share of the ceiling used, 1 at most; None with no ceiling
    pub used: Option<f64>,
    /// that ceiling is where the chat compacts
    pub compacts: bool,
    /// `190k / 250k`, or `155k` with no ceiling
    pub figures: String,
}

pub fn context_figures(row: &Value) -> Option<ContextFigures> {
    let c = get(row, "ctx")?;
    let used = get(c, "used")?.as_i64()?;
    let ceiling = get(c, "ceiling").and_then(Value::as_i64).filter(|&n| n > 0);
    Some(ContextFigures {
        used: ceiling.map(|of| (used.max(0) as f64 / of as f64).min(1.0)),
        compacts: ceiling.is_some() && t(c, "compacts"),
        figures: match ceiling {
            Some(of) => format!("{} / {}", count_words(used), count_words(of)),
            None => count_words(used),
        },
    })
}

/// What a chat's card says of its context; empty with no figure.
pub fn context_words(row: &Value) -> String {
    let Some(c) = get(row, "ctx") else {
        return String::new();
    };
    let Some(used) = get(c, "used").and_then(Value::as_i64) else {
        return String::new();
    };
    let used = count_words(used);
    let ceiling = get(c, "ceiling").and_then(Value::as_i64);
    match (context_left(row), ceiling) {
        (Some((left, _)), Some(of)) => {
            let of = count_words(of);
            if t(c, "compacts") {
                format!("{left}% left before compact ({used} of {of})")
            } else {
                format!("{left}% context left ({used} of {of})")
            }
        }
        _ => format!("{used} in context"),
    }
}

/// `-like` with a lone '*' at either end or both, any case.
fn like(text: &str, pat: &str) -> bool {
    let t = text.to_lowercase();
    let p = pat.to_lowercase();
    match (p.strip_prefix('*'), p.strip_suffix('*')) {
        (Some(_), Some(_)) if p.len() >= 2 => t.contains(&p[1..p.len() - 1]),
        (Some(tail), _) => t.ends_with(tail),
        (_, Some(head)) => t.starts_with(head),
        _ => t == p,
    }
}

/// Get-ChatOverlayNoteNotice: one of the header's notes as its marker's
/// row, `i` its place among the notes of its kind.
pub fn note_notice(note: &Value, i: i64) -> Value {
    let text = s(note, "text");
    let tone = s(note, "tone");
    let kind = s(note, "kind");
    // the Rust host's service badge (collect's `service`): before the
    // error check, so an outage is no ERROR and raises no red `!` box
    let (id, word) = if eq(&kind, "service") {
        (format!("service:{i}"), "STATUS")
    } else if eq(&kind, "memory") {
        ("memory".to_string(), "MEMORY")
    } else if eq(&kind, "leak") {
        (format!("leak:{i}"), "LEAK")
    } else if eq(&kind, "state") {
        ("state".into(), "STATE")
    } else if like(&text, "usage:*") {
        ("usage".into(), "USAGE")
    } else if like(&text, "*watcher stopped*") {
        ("watcher".into(), "WATCHER")
    } else if like(&text, "next queued prompt:*") {
        ("next".into(), "NEXT")
    } else if eq(&tone, "error") {
        ("error".into(), "ERROR")
    } else {
        (format!("note:{i}"), "NOTE")
    };
    json!({ "key": format!("notice:{id}"), "kind": "notice", "provider": "", "sessionId": "", "cwd": "",
        "tone": tone, "word": word, "text": text })
}

/// The header's markers (Add-ChatOverlayHeadNotices): each note but the
/// ask's and a reload's, each kind counted apart, then the ask's banner.
pub fn head_notices(snap: &Value, now_ms: i64, wall: Wall) -> Vec<Value> {
    let none = Value::Null;
    let header = get(snap, "header").unwrap_or(&none);
    let mut seen: Vec<(String, i64)> = Vec::new();
    let mut out = Vec::new();
    let notes: Vec<&Value> = match get(header, "notes") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(x) => vec![x],
    };
    for note in notes {
        let k = s(note, "kind");
        if !clock::truthy(Some(note)) || is_in(&k, &["ask", "reload"]) {
            continue;
        }
        let i = match seen.iter_mut().find(|(n, _)| eq(n, &k)) {
            Some((_, c)) => {
                *c += 1;
                *c - 1
            }
            None => {
                seen.push((k.clone(), 1));
                0
            }
        };
        out.push(note_notice(note, i));
    }
    if let Some(ask) = get(header, "ask").filter(|a| clock::truthy(Some(a))) {
        out.push(ask_notice(ask, now_ms, wall));
    }
    out
}

/// Add-ChatOverlayAsk's marker row.
pub fn ask_notice(ask: &Value, now_ms: i64, wall: Wall) -> Value {
    let keys: Vec<String> = list(ask, "keys")
        .iter()
        .map(|x| clock::text(Some(x)))
        .collect();
    let titles: Vec<String> = list(ask, "titles")
        .iter()
        .map(|x| clock::text(Some(x)))
        .collect();
    let left: Vec<String> = list(ask, "left")
        .iter()
        .map(|x| clock::text(Some(x)))
        .collect();
    let mut lines = vec![ask_line(ask, now_ms, wall)];
    lines.extend(titles.iter().cloned());
    lines.extend(left.iter().cloned());
    let mut row = json!({ "key": "ask", "kind": "ask", "provider": "", "sessionId": "", "cwd": "",
        "count": n(ask, "count"), "keys": keys, "titles": titles, "restart": n(ask, "restart"),
        "tone": "cutoff", "word": "CONTINUE?", "text": lines.join("\n") });
    // the N the watcher runs with, said only where it is more than one
    // (Add-ChatOverlayAsk): the chip's tip says how they go
    if n(ask, "slots") > 1 {
        row["slots"] = json!(n(ask, "slots"));
    }
    row
}

/// The permission requests open, in the header where this panel put them
/// (app/permits.rs): the host's snapshot has none.
pub fn permits(snap: &Value) -> Vec<&Value> {
    get(snap, "header").map_or_else(Vec::new, |h| list(h, "permit"))
}

/// A permission request's marker row: a queued run, or a chat of the user's
/// own, waits for an allow or a deny, given in the Queue window or on the
/// phone. `job` is what See it opens the window at: the job, or a chat's
/// request's own line (`live:<rid>`).
pub fn permit_notice(p: &Value, wall: Wall) -> Value {
    let (job, rid, title) = (s(p, "job"), s(p, "rid"), s(p, "title"));
    let (tool, until) = (s(p, "tool"), wall(n(p, "until")).format("%H:%M"));
    let key = format!("permit:{job}:{rid}");
    let live = job == chatq_core::permitlive::LIVE;
    // first of all, as the strip cuts the end: why the call is risky, where
    // anything is said of it
    let mut why = chatq_core::risk::words(&s(p, "risk"));
    if !why.is_empty() {
        why.push_str(" - ");
    }
    let (job, text) = if live {
        // no job, so no number: the chat's title says who
        let text = format!(
            "{why}{title} asks: {tool}\nAnswer in the Queue window or in the chat by {until}"
        );
        (format!("{job}:{rid}"), text)
    } else {
        let text = format!(
            "{why}#{} asks: {tool}\n{title}\nAnswer in the Queue window by {until}",
            n(p, "seq")
        );
        (job, text)
    };
    json!({ "key": key, "kind": "permit", "provider": "", "sessionId": "", "cwd": "",
        "job": job, "rid": rid, "title": title, "tone": "waiting", "word": "ALLOW?", "text": text })
}

/// The snapshot's reload asks (Get-ChatOverlayReloads).
pub fn reloads(snap: &Value) -> Vec<&Value> {
    get(snap, "header").map_or_else(Vec::new, |h| list(h, "reload"))
}

/// Add-ChatOverlayReload's marker row.
pub fn reload_notice(reload: &Value) -> Value {
    let pid = n(reload, "pid");
    let tip = s(reload, "text");
    let text = if tip.is_empty() {
        reload_text(reload)
    } else {
        format!("{}\n{tip}", reload_text(reload))
    };
    json!({ "key": format!("reload:{pid}"), "kind": "reload", "provider": "", "sessionId": "", "cwd": "",
        "pid": pid, "id": s(reload, "id"), "state": s(reload, "state"), "window": s(reload, "window"),
        "tone": "dim", "word": "RELOAD?", "text": text })
}

/// Get-ChatOverlayNoticeModel: a marker's card - word, tone, text.
pub fn notice_model(row: &Value) -> Option<(String, String, String)> {
    if !row.is_object() || !is_in(&s(row, "kind"), &["notice", "ask", "reload", "permit"]) {
        return None;
    }
    Some((s(row, "word"), s(row, "tone"), s(row, "text")))
}

/// Get-ChatOverlaySayWord.
pub fn say_word(kind: &str, tone: &str) -> &'static str {
    let warn = eq(tone, "warn");
    match kind.to_ascii_lowercase().as_str() {
        "busy" => "OPENING",
        "late" => "NO ANSWER",
        "nostart" => "NOT OPENED",
        "delete-tab" => "DELETED",
        "archive-tab" => "ARCHIVED",
        "delete" if warn => "NOT DELETED",
        "delete" => "DELETED",
        "archive" if warn => "NOT ARCHIVED",
        "archive" => "ARCHIVED",
        "snooze" => "SNOOZED",
        "reload" => "RELOAD",
        "next" => "NEXT",
        _ if warn => "NOT OPENED",
        _ => "OPENED",
    }
}

/// Add-ChatOverlayOpenSay's marker row.
pub fn said_notice(kind: &str, tone: &str, text: &str, about: &str) -> Value {
    json!({ "key": "notice:said", "kind": "notice", "provider": "", "sessionId": "", "cwd": "",
        "tone": tone, "word": say_word(kind, tone), "text": text, "about": about })
}

/// Why a chat needs the user, the most urgent first: what the next-chat walk
/// takes (app/next.rs), what gives a project's title its click, and what a
/// folded title's mark says (card::quest_folded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Waiting,
    Cut,
    Unread,
}

impl Need {
    /// The mark that stands for it (art::mark).
    pub fn mark(self) -> &'static str {
        match self {
            Need::Waiting => "waiting",
            Need::Cut => "cut",
            Need::Unread => "unread",
        }
    }

    /// The look's colour of it, a state's.
    pub fn color(self) -> &'static str {
        match self {
            Need::Waiting => "waiting",
            Need::Cut => "cutoff",
            Need::Unread => "busy",
        }
    }
}

/// Why `row` needs the user; None for one that does not, and for a VS Code
/// task, a Recent line or a demo's row, which the walk skips.
pub fn need(row: &Value) -> Option<Need> {
    if row_task(row) || eq(&s(row, "kind"), "recent") || s(row, "key").starts_with("demo:") {
        return None;
    }
    let status = s(row, "status");
    if is_in(&status, &["waiting", "needs-input"]) {
        Some(Need::Waiting)
    } else if eq(&status, "cutoff") {
        (!continues(row)).then_some(Need::Cut)
    } else {
        t(row, "unread").then_some(Need::Unread)
    }
}

/// A cut-off chat that goes on by itself: nothing is asked of the user.
fn continues(row: &Value) -> bool {
    get(row, "auto").is_some_and(|a| is_in(&s(a, "state"), &["armed", "due"]))
        || get(row, "job").is_some_and(|j| eq(&s(j, "state"), "queued"))
}

/// The most urgent need among `rows`, and how many have it, those that
/// cannot be opened among them.
pub fn most_urgent(rows: &[&Value]) -> Option<(Need, usize)> {
    [Need::Waiting, Need::Cut, Need::Unread]
        .into_iter()
        .find_map(|kind| {
            let n = rows.iter().filter(|r| need(r) == Some(kind)).count();
            (n > 0).then_some((kind, n))
        })
}

/// What the folded panel counts, in words (compact) and in marks
/// (compact_marks) alike.
struct Counts {
    asks: i64,
    need: i64,
    reloads: i64,
    new: i64,
    /// cut off and offered to continue
    can: i64,
    /// cut off without that offer, `auto` of them going on by themselves
    cut: i64,
    auto: i64,
    busy: i64,
    running: i64,
    idle: i64,
    queued: i64,
}

fn counts(snap: &Value) -> Counts {
    let none = Value::Null;
    let c = get(snap, "counts").unwrap_or(&none);
    let header = get(snap, "header").unwrap_or(&none);
    let may = |k: &str| if get(c, k).is_some() { n(c, k) } else { 0 };
    let can = get(header, "ask").map_or(0, |a| n(a, "count"));
    Counts {
        asks: permits(snap).len() as i64,
        need: n(c, "waiting") + n(c, "needsInput"),
        reloads: reloads(snap).len() as i64,
        new: may("unread"),
        can,
        cut: (may("cutOff") - can).max(0),
        auto: may("auto"),
        busy: n(c, "busy"),
        running: n(c, "running"),
        idle: n(c, "idle"),
        queued: n(c, "queued"),
    }
}

/// Add-ChatOverlayCompact's dot and words.
pub fn compact(snap: &Value) -> (&'static str, String) {
    let c = counts(snap);
    let mut bits: Vec<String> = Vec::new();
    // first, as in the strip: a run is stopped until it is answered
    let asks = c.asks;
    if asks != 0 {
        bits.push(format!(
            "{asks} permission{} asked",
            if asks != 1 { "s" } else { "" }
        ));
    }
    if c.need != 0 {
        bits.push(format!("{} waiting", c.need));
    }
    let rl = c.reloads;
    if rl != 0 {
        bits.push(format!(
            "{rl} reload{} asked",
            if rl != 1 { "s" } else { "" }
        ));
    }
    if c.new != 0 {
        bits.push(format!("{} new", c.new));
    }
    if c.can != 0 {
        bits.push(format!("{} can continue", c.can));
    }
    let (cut, auto) = (c.cut, c.auto);
    if cut != 0 {
        bits.push(if auto != 0 {
            format!("{cut} cut off ({auto} auto)")
        } else {
            format!("{cut} cut off")
        });
    }
    for (k, says) in [
        (c.busy, "working"),
        (c.running, "running"),
        (c.idle, "idle"),
        (c.queued, "queued"),
    ] {
        if k != 0 {
            bits.push(format!("{k} {says}"));
        }
    }
    let state = if c.need != 0 || asks != 0 {
        "waiting"
    } else if cut != 0 || c.can != 0 {
        "cutoff"
    } else if c.busy != 0 {
        "busy"
    } else if c.running != 0 {
        "running"
    } else {
        "idle"
    };
    let text = if bits.is_empty() {
        "no chats open".to_string()
    } else {
        bits.join(&format!(" {DOT} "))
    };
    (state, text)
}

/// compact's counts as the folded panel draws them: a mark (art::mark), the
/// look's colour and the figure, in compact's order but idle last, the
/// quietest. None that is zero; none at all for compact's `no chats open`.
pub fn compact_marks(snap: &Value) -> Vec<(&'static str, &'static str, i64)> {
    let c = counts(snap);
    [
        ("shield", "waiting", c.asks),
        ("waiting", "waiting", c.need),
        ("again", "waiting", c.reloads),
        ("unread", Need::Unread.color(), c.new),
        ("cut", "cutoff", c.can + c.cut),
        ("run", "running", c.busy + c.running),
        ("queued", "queued", c.queued),
        // at rest, not the tick: that says something has finished
        ("moon", "dim", c.idle),
    ]
    .into_iter()
    .filter(|m| m.2 != 0)
    .collect()
}

/// The "+N more" line under the rows (Update-ChatOverlayView).
pub fn more_line(rest: &[&Value]) -> String {
    // a VS Code task that ended well is no idle chat
    let idle = rest
        .iter()
        .filter(|r| eq(&s(r, "status"), "idle") && !row_task(r))
        .count();
    let q = rest
        .iter()
        .filter(|r| eq(&s(r, "status"), "queued"))
        .count();
    let mut bits = Vec::new();
    if idle != 0 {
        bits.push(format!("{idle} idle"));
    }
    if q != 0 {
        bits.push(format!("{q} queued"));
    }
    let mut t = format!("+{} more", rest.len());
    if !bits.is_empty() {
        t += &format!(" {DOT} {}", bits.join(", "));
    }
    t
}

/// How near its own `at` an entry's `spentAt` keeps its gauge up: 5 h, the
/// 5h window's length (chatq-overlay-collect's `usage::SPENT_SPAN_MS` is
/// the same).
const SPENT_SPAN_MS: i64 = 5 * 3_600_000;

/// Select-ChatOverlayActiveUsage: the usage of a provider a row is open
/// for, or that was spent within 5 h of the figure (its `spentAt`, near
/// its `at`) - usage spent elsewhere (claude.ai on the web, the Antigravity
/// sidebar, another PC on the same account) shows too. Pure on the
/// snapshot. "Near" is measured from the snapshot's own `at` when it has
/// one (else the entry's): a figure no longer asked or read (a cached file
/// not written to, an ask failing for days) keeps its `at` and `spentAt`
/// for good, and measured against itself it would hold its gauge up.
pub fn active_usage(snap: &Value) -> Vec<&Value> {
    let open: Vec<String> = list(snap, "rows")
        .iter()
        .map(|r| s(r, "provider").to_lowercase())
        .collect();
    let now = get(snap, "at").and_then(Value::as_f64);
    get(snap, "header").map_or_else(Vec::new, |h| {
        list(h, "usage")
            .into_iter()
            .filter(|u| {
                open.contains(&s(u, "provider").to_lowercase())
                    || get(u, "spentAt").and_then(Value::as_f64).is_some_and(|sp| {
                        now.unwrap_or_else(|| n(u, "at") as f64) - sp <= SPENT_SPAN_MS as f64
                    })
            })
            .collect()
    })
}

/// active_usage with the provider nearest its limit first, as the desk
/// device orders it (usageOrder in device/src/ui/hud_main.cpp): by the
/// greater share used of its 5h and its week, or of all its windows where
/// it has neither (Copilot). Equals keep the snapshot's order.
pub fn usage_order(snap: &Value) -> Vec<&Value> {
    let most = |u: &Value| {
        let of = |main: bool| {
            list(u, "windows")
                .into_iter()
                .filter(|w| !main || ["5h", "week"].iter().any(|l| eq(s(w, "label").trim(), l)))
                .map(|w| f(w, "percent").clamp(0.0, 100.0))
                .reduce(f64::max)
        };
        of(true).or_else(|| of(false)).unwrap_or(0.0)
    };
    let mut all = active_usage(snap);
    all.sort_by(|a, b| most(b).total_cmp(&most(a)));
    all
}

/// A gauge's letters (Add-ChatOverlayGauge -Letter).
pub fn gauge_letter(provider: &str) -> String {
    if let Some(l) = chatq_core::provider::letter_of(&provider.to_lowercase()) {
        return l.into();
    }
    let u: Vec<u16> = provider.encode_utf16().take(2).collect();
    String::from_utf16_lossy(&u)
}

/// The colour name a usage window's share is drawn in, one rule for the
/// gauges and their cards: "faint" when the figure is stale, "critical"
/// when limited, else the window's severity where that is a warning or
/// worse, else "text".
pub fn window_tone(stale: bool, win: &Value) -> &'static str {
    let sev = s(win, "severity");
    if stale {
        "faint"
    } else if t(win, "limited") || eq(&sev, "critical") {
        "critical"
    } else if eq(&sev, "warning") {
        "warning"
    } else {
        "text"
    }
}

/// A quest's name as the list and its banners say it: the row's title, else
/// its project; empty where both are blank.
pub fn quest_title(row: &Value) -> String {
    [s(row, "title"), s(row, "project")]
        .into_iter()
        .find(|t| !t.trim().is_empty())
        .unwrap_or_default()
}

/// Test-ChatOverlayFullScreenState: busy, full screen and presentation
/// hold the screen.
pub fn full_screen_state(state: i32) -> bool {
    matches!(state, 2..=4)
}

/// Update-ChatOverlayTray's colour name: the most urgent state.
pub fn tray_name(snap: &Value) -> &'static str {
    let none = Value::Null;
    let c = get(snap, "counts").unwrap_or(&none);
    let cut = if get(c, "cutOff").is_some() {
        n(c, "cutOff")
    } else {
        0
    };
    if n(c, "waiting") + n(c, "needsInput") != 0 {
        "waiting"
    } else if cut != 0 {
        "cutoff"
    } else if t(c, "busy") {
        "busy"
    } else if t(c, "running") {
        "running"
    } else {
        "idle"
    }
}

/// Test-ChatOverlayCardRow: a row a card is for.
pub fn card_row(row: &Value) -> bool {
    row.is_object()
        && is_in(
            &s(row, "kind"),
            &[
                "session", "cutoff", "recent", "job", "usage", "notice", "ask", "reload", "task",
                "permit",
            ],
        )
}

/// A tile's mark (New-ChatOverlayTile): where a chat runs; a VS Code
/// task's is its own.
pub fn tile_mark(row: &Value) -> &'static str {
    if row_task(row) {
        return "task";
    }
    if !eq(&s(row, "kind"), "session") {
        return "none";
    }
    match s(row, "where").to_ascii_lowercase().as_str() {
        "vscode" => "vscode",
        "terminal" => "terminal",
        "run" => "run",
        _ => "window",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveDateTime, Utc};

    #[test]
    fn the_branch_and_context_come_apart_for_the_cards_marks() {
        let branch = |w: &str| branch_parts(&json!({ "branch": w }));
        assert_eq!(branch("branch main"), Some(("main".to_string(), false)));
        assert_eq!(
            branch("detached at 1a2b3c4"),
            Some(("1a2b3c4".to_string(), true))
        );
        // words it does not know are kept whole
        assert_eq!(branch("main"), Some(("main".to_string(), false)));
        assert_eq!(branch_parts(&json!({})), None);
        let ctx = |used: i64, ceiling: Option<i64>, compacts: bool| {
            let row = json!({ "ctx": { "used": used, "ceiling": ceiling, "compacts": compacts } });
            let x = context_figures(&row).unwrap();
            (x.used, x.compacts, x.figures)
        };
        let want = |used, compacts, figures: &str| (used, compacts, figures.to_string());
        assert_eq!(
            ctx(190_000, Some(250_000), true),
            want(Some(0.76), true, "190k / 250k")
        );
        assert_eq!(
            ctx(271_000, Some(250_000), false),
            want(Some(1.0), false, "271k / 250k")
        );
        // no ceiling: no share and nothing to compact at
        assert_eq!(ctx(155_000, None, true), want(None, false, "155k"));
        assert!(context_figures(&json!({})).is_none());
    }

    /// A project's need is the most urgent kind among its chats, with that
    /// kind's count; a chat that cannot be opened counts all the same.
    #[test]
    fn a_titles_need_is_the_most_urgent_kind_of_its_chats() {
        let row =
            |status: &str, unread: bool| json!({ "key": "k", "status": status, "unread": unread });
        let most = |rows: &[Value]| most_urgent(&rows.iter().collect::<Vec<_>>());
        let blocked = json!({ "key": "j:1", "kind": "job", "status": "needs-input" });
        let mut armed = row("cutoff", false);
        armed["auto"] = json!({ "state": "armed" });
        let done = row("idle", true);
        assert_eq!(
            most(&[
                done.clone(),
                row("cutoff", false),
                row("waiting", false),
                blocked
            ]),
            Some((Need::Waiting, 2))
        );
        assert_eq!(
            most(&[done.clone(), row("cutoff", false), row("cutoff", false)]),
            Some((Need::Cut, 2))
        );
        // one that goes on by itself asks nothing
        assert_eq!(most(&[armed.clone(), done]), Some((Need::Unread, 1)));
        assert_eq!(most(&[armed, row("busy", false), row("idle", false)]), None);
    }

    /// The folded panel's marks count what compact's words count, in its
    /// order but idle last, zeros left out.
    #[test]
    fn the_folded_marks_are_compacts_counts() {
        let snap = json!({
            "header": { "permit": [{}], "reload": [{}, {}], "ask": { "count": 1 } },
            "counts": { "waiting": 1, "needsInput": 1, "unread": 3, "cutOff": 2,
                        "busy": 2, "running": 1, "idle": 4, "queued": 5 },
        });
        assert_eq!(
            compact_marks(&snap),
            [
                ("shield", "waiting", 1),
                ("waiting", "waiting", 2),
                ("again", "waiting", 2),
                ("unread", "busy", 3),
                ("cut", "cutoff", 2),
                ("run", "running", 3),
                ("queued", "queued", 5),
                ("moon", "dim", 4),
            ]
        );
        for (mark, ..) in compact_marks(&snap) {
            assert_ne!(crate::art::mark(mark), Default::default(), "{mark}");
        }
        assert_eq!(
            compact_marks(&json!({ "counts": { "idle": 1 } })),
            [("moon", "dim", 1)]
        );
        assert!(compact_marks(&json!({ "counts": {} })).is_empty());
        assert_eq!(compact(&json!({ "counts": {} })).1, "no chats open");
    }

    #[test]
    fn context_words_and_tones_follow_the_share_left() {
        let row = |used: i64, ceiling: Option<i64>, compacts: bool| json!({ "ctx": { "used": used, "ceiling": ceiling, "compacts": compacts } });
        for (used, left, tone) in [
            (69_000, 31, None),
            (70_000, 30, Some("warning")),
            (89_000, 11, Some("warning")),
            (90_000, 10, Some("critical")),
            (100_000, 0, Some("critical")),
        ] {
            let r = row(used, Some(100_000), false);
            assert_eq!(context_left(&r), Some((left, tone)), "{used}");
        }
        assert_eq!(
            context_words(&row(155_000, Some(250_000), true)),
            "38% left before compact (155k of 250k)"
        );
        assert_eq!(
            context_words(&row(76_000, Some(200_000), false)),
            "62% context left (76k of 200k)"
        );
        assert_eq!(
            context_words(&row(271_000, Some(250_000), true)),
            "0% left before compact (271k of 250k)"
        );
        assert_eq!(context_words(&row(155_000, None, false)), "155k in context");
        assert_eq!(context_left(&row(155_000, None, false)), None);
        assert_eq!(context_words(&json!({})), "");
    }

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    #[test]
    fn a_chats_own_request_is_named_by_its_title() {
        let p = json!({ "job": "live", "rid": "r1", "seq": 0, "title": "Tidy the notes",
            "tool": "Bash", "until": 36_000_000 + 17 * 60_000 });
        let n = permit_notice(&p, &utc);
        assert_eq!(
            (n["key"].as_str(), n["job"].as_str()),
            (Some("permit:live:r1"), Some("live:r1"))
        );
        assert_eq!(
            n["text"],
            "Tidy the notes asks: Bash\nAnswer in the Queue window or in the chat by 10:17"
        );
    }

    /// Why the call is risky stands first; a letter not known here,
    /// or none, says nothing.
    #[test]
    fn a_risky_request_says_why_after_the_tool() {
        let said = |risk: &str| {
            let p = json!({ "job": "live", "rid": "r1", "title": "Webshop", "tool": "Bash",
                "risk": risk, "until": 36_000_000 });
            let text = permit_notice(&p, &utc)["text"]
                .as_str()
                .unwrap()
                .to_string();
            text.lines().next().unwrap().to_string()
        };
        assert_eq!(said("d"), "DELETES FILES - Webshop asks: Bash");
        assert_eq!(said("fi"), "FORCE PUSH, INSTALLS - Webshop asks: Bash");
        assert_eq!(said("z"), "Webshop asks: Bash");
        assert_eq!(said(""), "Webshop asks: Bash");
        // a queued run's, the same
        let p = json!({ "job": "j1", "rid": "r1", "seq": 12, "title": "Fix the login",
            "tool": "Bash", "risk": "d", "until": 36_000_000 });
        assert_eq!(
            permit_notice(&p, &utc)["text"],
            "DELETES FILES - #12 asks: Bash\nFix the login\nAnswer in the Queue window by 10:00"
        );
    }

    /// A permission request's notice: three lines, one reply that only opens
    /// the Queue window, and first in the tray's and the folded panel's words.
    #[test]
    fn a_permission_request_says_who_asks_and_until_when() {
        let p = json!({ "job": "j1", "rid": "r1", "seq": 12, "title": "Fix the login",
            "tool": "Bash", "until": 36_000_000 + 17 * 60_000 });
        let n = permit_notice(&p, &utc);
        assert_eq!(n["key"], "permit:j1:r1");
        assert_eq!(
            (n["word"].as_str(), n["tone"].as_str()),
            (Some("ALLOW?"), Some("waiting"))
        );
        assert_eq!(
            n["text"],
            "#12 asks: Bash\nFix the login\nAnswer in the Queue window by 10:17"
        );
        assert!(card_row(&n) && notice_model(&n).is_some());
        let replies = card_replies(&n);
        assert_eq!(replies.len(), 1);
        assert_eq!(
            (replies[0].id, replies[0].text.as_str()),
            ("permit-see", "See it")
        );
        let snap = json!({ "header": { "permit": [p] }, "counts": {} });
        assert_eq!(permits(&snap).len(), 1);
        assert_eq!(
            compact(&snap),
            ("waiting", "1 permission asked".to_string())
        );
        assert!(clock::tooltip(&snap, 0, &utc).contains("1 permission asked"));
    }

    /// Stale is faint whatever the window says, a limit critical; else only
    /// a warning or worse of the server's takes its own name.
    #[test]
    fn a_windows_tone_is_stale_then_limit_then_severity() {
        let w = |percent: i64, severity: &str, limited: bool| json!({ "percent": percent, "severity": severity, "limited": limited });
        assert_eq!(window_tone(true, &w(95, "critical", true)), "faint");
        assert_eq!(window_tone(false, &w(40, "normal", true)), "critical");
        assert_eq!(window_tone(false, &w(50, "Critical", false)), "critical");
        assert_eq!(window_tone(false, &w(60, "warning", false)), "warning");
        assert_eq!(window_tone(false, &w(80, "normal", false)), "text");
        assert_eq!(window_tone(false, &w(99, "some-new-word", false)), "text");
        assert_eq!(window_tone(false, &json!({ "percent": 99 })), "text");
    }

    /// A blank title gives the project; both blank give none.
    #[test]
    fn a_quests_name_is_its_title_else_its_project() {
        let name = |title: &str, project: &str| {
            quest_title(&json!({ "title": title, "project": project }))
        };
        assert_eq!(name("Fix it", "app"), "Fix it");
        assert_eq!(name("  ", "app"), "app");
        assert_eq!(name("", " "), "");
    }

    /// A VS Code task's row takes nothing a chat's does, not even one that
    /// carries a chat's fields, and holds no gauge up; it has a card.
    #[test]
    fn a_task_row_takes_no_chat_action() {
        for status in ["running", "queued", "waiting", "idle"] {
            let row = json!({ "key": "t:7:1", "kind": "task", "status": status, "title": "Package",
                "provider": "claude", "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c",
                "auto": { "state": "ready" } });
            assert!(!row_deletable(&row), "{status}");
            // its own words only (chip_actions)
            let acts: Vec<String> = chip_actions(&row)
                .iter()
                .map(|a| a.id.to_string())
                .collect();
            let own: &[&str] = if status == "waiting" {
                &["task-go", "task-clear", "open"]
            } else {
                &["open"]
            };
            assert_eq!(acts, own, "{status}");
            // a held queue's two answers are its card's replies
            let replies: Vec<&str> = card_replies(&row).iter().map(|r| r.id).collect();
            assert_eq!(replies, own[..own.len() - 1], "{status}");
            assert!(card_row(&row) && tile_mark(&row) == "task", "{status}");
        }
        let snap = json!({ "at": 1, "header": { "usage": [{ "provider": "claude" }] },
            "rows": [{ "key": "t:7:1", "kind": "task", "status": "running" }] });
        assert!(active_usage(&snap).is_empty());
    }

    /// A gauge shows for a provider a row is open for, or whose usage was
    /// spent within 5 h of the figure (spentAt near at), claude.ai on the
    /// web or the Antigravity sidebar included; a figure with none, or 5 h
    /// and a ms before, only with a row open.
    #[test]
    fn a_gauge_shows_for_a_row_open_or_usage_spent_within_5h_of_the_figure() {
        const H: i64 = 3_600_000;
        let at = 1_792_465_200_000_i64;
        let usage = json!([
            { "provider": "Claude", "at": at, "spentAt": at - 5 * H },
            { "provider": "Codex", "at": at, "spentAt": at - 5 * H - 1 },
            { "provider": "Copilot", "at": at, "spentAt": null },
            { "provider": "Antigravity", "at": at, "spentAt": at - 1000 },
            { "provider": "Other", "at": at }
        ]);
        let names = |snap: &Value| -> Vec<String> {
            active_usage(snap)
                .iter()
                .map(|u| s(u, "provider"))
                .collect()
        };
        let none = json!({ "rows": [], "header": { "usage": usage } });
        assert_eq!(names(&none), ["Claude", "Antigravity"]);
        let open = json!({ "rows": [{ "provider": "COPILOT" }], "header": { "usage": usage } });
        assert_eq!(names(&open), ["Claude", "Copilot", "Antigravity"]);
        // the snapshot's own `at` is the "now": a figure left standing drops
        let late = json!({ "at": at + 6 * H, "rows": [], "header": { "usage": [
            { "provider": "Claude", "at": at, "spentAt": at },
            { "provider": "Codex", "at": at, "spentAt": at + 2 * H }] } });
        assert_eq!(names(&late), ["Codex"]);
    }

    /// A Codex chat's watch row, as the collector makes it of an ended job's
    /// tab: the open is the job's watch tab, and nothing of it is deleted.
    #[test]
    fn a_codex_watch_row_opens_its_job_and_is_not_deleted() {
        let sid = "aaaaaaaa-0000-4000-8000-000000000001";
        let watch = json!({ "key": "s:a", "kind": "session", "provider": "codex",
            "status": "idle", "chat": "idle", "sessionId": sid, "cwd": r"C:\w\p",
            "tab": true, "watchJob": "wd1", "ended": "done", "where": "vscode" });
        assert_eq!(row_watch_job(&watch), "wd1");
        assert!(row_openable(&watch));
        assert!(!row_deletable(&watch));
        let acts = chip_actions(&watch);
        let ids: Vec<(&str, &str, bool)> = acts
            .iter()
            .map(|a| (a.id, a.label.as_str(), a.disabled))
            .collect();
        assert_eq!(ids, [("open", "watch", false), ("delete", "delete", true)]);
        assert!(
            acts[1].tip.starts_with("Only a Claude chat"),
            "{}",
            acts[1].tip
        );
        // no job: a Codex chat is opened by nothing here
        let bare = json!({ "kind": "session", "provider": "codex", "sessionId": sid,
            "cwd": r"C:\w\p", "tab": true });
        assert_eq!(row_watch_job(&bare), "");
        assert!(!row_openable(&bare) && chip_actions(&bare).is_empty());
        // a Claude row has no watch job, whatever it carries, and is opened
        // and deleted as before
        let claude = json!({ "kind": "session", "provider": "claude", "status": "idle",
            "sessionId": sid, "cwd": r"C:\w\p", "watchJob": "wd1" });
        assert_eq!(row_watch_job(&claude), "");
        assert!(row_openable(&claude) && row_deletable(&claude));
        // a Copilot CLI chat opens while a process holds it, and is never
        // deleted here
        let mut cli = claude.clone();
        cli["provider"] = json!("copilotcli");
        cli["where"] = json!("terminal");
        cli["pids"] = json!([4242]);
        cli["cwd"] = json!("");
        // with a job's watch tab, that opens instead (below)
        cli.as_object_mut().unwrap().remove("watchJob");
        assert_eq!(row_terminal_pids(&cli), [4242]);
        assert!(row_openable(&cli) && !row_deletable(&cli));
        let acts = chip_actions(&cli);
        assert_eq!(acts[0].tip, TERMINAL_OPEN_TIP);
        assert!(acts[1].disabled && acts[1].tip == COPILOT_DELETE_TIP);
        cli["kind"] = json!("recent");
        assert!(!row_deletable(&cli));
        cli["pids"] = json!([]);
        assert!(!row_openable(&cli));
        assert!(row_terminal_pids(&claude).is_empty());
        assert_eq!(chip_actions(&claude)[0].label, "open");
        // a Codex row with a job id but no folder or a chat id has nothing to open
        let mut no_cwd = watch.clone();
        no_cwd["cwd"] = json!("");
        assert!(!row_openable(&no_cwd));
        // a job's own row, or any other kind, is not touched
        assert!(row_deletable(
            &json!({ "kind": "job", "provider": "codex" })
        ));
        assert!(!row_deletable(
            &json!({ "kind": "session", "provider": "codex", "status": "idle" })
        ));
        // the oracle's rows carry no provider: still as it answered
        assert!(row_deletable(
            &json!({ "kind": "session", "status": "idle" })
        ));
    }

    #[test]
    fn another_providers_chat_in_a_terminal_is_brought_forward() {
        let sid = "aaaaaaaa-0000-4000-8000-000000000001";
        for provider in ["codex", "antigravity", "copilotcli"] {
            // no folder is needed: the terminal is found by the processes
            let row = json!({ "kind": "session", "provider": provider, "status": "idle",
                "sessionId": sid, "cwd": "", "pids": [7, 9], "where": "terminal" });
            assert_eq!(row_terminal_pids(&row), [7, 9], "{provider}");
            assert!(row_openable(&row) && !row_in_vscode(&row), "{provider}");
            let acts = chip_actions(&row);
            assert_eq!((acts[0].id, acts[0].label.as_str()), ("open", "open"));
            assert_eq!(acts[0].tip, TERMINAL_OPEN_TIP);
            assert!(acts[1].disabled, "{provider}");
            // no holder found: nothing to bring forward
            let mut none = row.clone();
            none["pids"] = json!([]);
            assert!(!row_openable(&none) && chip_actions(&none).is_empty());
        }
        // a Claude chat's terminal is looked up by its open, not taken from
        // the row
        for provider in ["claude", ""] {
            let row = json!({ "kind": "session", "provider": provider, "sessionId": sid,
                "cwd": r"C:\w\p", "pids": [7], "where": "terminal" });
            assert!(row_terminal_pids(&row).is_empty() && !row_in_vscode(&row));
        }
    }

    #[test]
    fn another_providers_chat_in_vs_code_is_offered_no_open() {
        let sid = "aaaaaaaa-0000-4000-8000-000000000001";
        for provider in ["codex", "antigravity", "copilotcli"] {
            let mut row = json!({ "kind": "session", "provider": provider, "status": "idle",
                "sessionId": sid, "cwd": r"C:\w\p", "pids": [7], "where": "vscode" });
            assert!(row_terminal_pids(&row).is_empty(), "{provider}");
            assert!(!row_openable(&row) && row_in_vscode(&row), "{provider}");
            assert!(chip_actions(&row).is_empty(), "{provider}");
            // with a job's watch tab, that is what opens, from a terminal's
            // row too
            row["watchJob"] = json!("wd1");
            for place in ["vscode", "terminal"] {
                row["where"] = json!(place);
                assert!(row_terminal_pids(&row).is_empty(), "{provider} {place}");
                assert!(row_openable(&row) && !row_in_vscode(&row));
                assert_eq!(chip_actions(&row)[0].label, "watch", "{provider} {place}");
            }
        }
    }

    /// The CLI's `/session delete` is not named for a chat VS Code runs.
    #[test]
    fn a_vs_code_copilot_chat_is_deleted_in_vs_code() {
        let sid = "aaaaaaaa-0000-4000-8000-000000000001";
        let mut row = json!({ "kind": "session", "provider": "copilotcli", "status": "idle",
            "sessionId": sid, "cwd": r"C:\w\p", "where": "vscode" });
        assert_eq!(copilot_delete_tip(&row), VSCODE_DELETE_TIP);
        row["watchJob"] = json!("wd1");
        let acts = chip_actions(&row);
        assert!(acts[1].disabled && acts[1].tip == VSCODE_DELETE_TIP);
        // a watch tab's own row is a CLI's chat, as a terminal's is
        row["tab"] = json!(true);
        assert_eq!(copilot_delete_tip(&row), COPILOT_DELETE_TIP);
        row["tab"] = json!(false);
        row["where"] = json!("terminal");
        assert_eq!(copilot_delete_tip(&row), COPILOT_DELETE_TIP);
    }

    fn rect(v: &Value) -> Rect {
        let a = v.as_array().unwrap();
        let g = |i: usize| a[i].as_i64().unwrap() as i32;
        Rect::new(g(0), g(1), g(2), g(3))
    }

    fn screen(v: &Value) -> Rect {
        Rect::new(
            n(v, "X") as i32,
            n(v, "Y") as i32,
            n(v, "Width") as i32,
            n(v, "Height") as i32,
        )
    }

    fn pair(v: Option<&Value>) -> (i32, i32) {
        v.and_then(Value::as_array).map_or((0, 0), |a| {
            (a[0].as_i64().unwrap() as i32, a[1].as_i64().unwrap() as i32)
        })
    }

    fn at(p: Option<(i32, i32)>) -> Value {
        p.map_or(Value::Null, |(x, y)| json!([x, y]))
    }

    fn strings(v: Option<&Value>) -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| a.iter().map(|x| clock::text(Some(x))).collect())
            .unwrap_or_default()
    }

    /// What the Rust port answers for a case, in the shape the PowerShell
    /// side wrote its answer.
    fn answer(input: &Value) -> Value {
        let i = input;
        match s(i, "kind").as_str() {
            "title" => json!(format_title(&s(i, "text"), n(i, "width") as usize)),
            "limit" => json!(limit_text(&s(i, "text"), n(i, "max"), t(i, "ellipsis"))),
            "autoTitle" => json!(auto_title(&s(i, "text"), n(i, "max"))),
            "askHead" => json!(ask_head(&i["ask"], n(i, "now"), &utc)),
            "askCount" => json!(ask_count(&i["ask"])),
            "askLeave" => json!(ask_leave_tip(&i["ask"])),
            "reloadText" => json!(reload_text(&i["reload"])),
            "chipActions" => Value::Array(
                chip_actions(&i["row"])
                    .iter()
                    .map(|a| json!({ "id": a.id, "label": a.label, "tip": a.tip, "disabled": a.disabled }))
                    .collect(),
            ),
            "openable" => json!(row_openable(&i["row"])),
            "deletable" => json!(row_deletable(&i["row"])),
            "pressCounts" => json!(press_counts(get(i, "shown").and_then(Value::as_i64), n(i, "press"), 300)),
            "chipTarget" => json!(chip_target(
                &s(i, "shown"),
                &s(i, "under"),
                f(i, "rested"),
                t(i, "onChip"),
                f(i, "sinceOver"),
                t(i, "down"),
                t(i, "blocked"),
                &s(i, "spent"),
                f(i, "delay"),
                300.0
            )),
            "step" => {
                let st0 = &i["state"];
                let mut st = ChipState {
                    under: s(st0, "under"),
                    under_at: get(st0, "underAt").and_then(Value::as_i64),
                    last_pos: s(st0, "lastPos"),
                    key: s(st0, "key"),
                    over_at: get(st0, "overAt").and_then(Value::as_i64),
                    spent: s(st0, "spent"),
                    armed: t(st0, "armed"),
                };
                step(&mut st, &s(i, "under"), &s(i, "pos"), t(i, "onChip"), n(i, "now"));
                json!({ "under": st.under, "underAt": st.under_at, "lastPos": st.last_pos, "key": st.key,
                    "overAt": st.over_at, "spent": st.spent, "armed": st.armed })
            }
            "cardLeft" => json!(room_left(rect(&i["panel"]), screen(&i["screen"]))),
            "chipLayout" => {
                let name: Vec<Rect> = i["name"].as_array().map_or_else(Vec::new, |a| a.iter().map(rect).collect());
                let got = chip_layout(
                    rect(&i["row"]),
                    rect(&i["line"]),
                    pair(get(i, "icons")),
                    pair(get(i, "words")),
                    screen(&i["screen"]),
                    &name,
                    get(i, "panel").filter(|p| !p.is_null()).map(rect),
                    n(i, "gap") as i32,
                    get(i, "wordsX").and_then(Value::as_i64).map(|x| x as i32),
                );
                got.map_or(Value::Null, |c| {
                    json!({ "X": c.x, "Y": c.y, "IconsAt": at(c.icons_at), "WordsAt": at(c.words_at),
                        "NameAt": at(c.name_at), "Left": c.left, "Out": c.out })
                })
            }
            "cardPlace" => {
                let c = card_placement(
                    rect(&i["panel"]),
                    rect(&i["row"]),
                    pair(get(i, "size")),
                    screen(&i["screen"]),
                    n(i, "gap") as i32,
                    (n(i, "push") as i32, n(i, "push") as i32),
                );
                json!({ "X": c.x, "Y": c.y, "Left": c.left })
            }
            "controlsPlace" => {
                let c = controls_placement(
                    rect(&i["panel"]),
                    pair(get(i, "size")),
                    screen(&i["screen"]),
                    n(i, "gap") as i32,
                    eq(&s(i, "prefer"), "below"),
                    n(i, "bar") as i32,
                    n(i, "box") as i32,
                    n(i, "inset") as i32,
                    n(i, "indent") as i32,
                );
                json!({ "X": c.x, "Y": c.y, "Side": if c.below { "below" } else { "above" },
                    "Align": if c.left { "Left" } else { "Right" } })
            }
            "controlsShown" => json!(controls_shown(
                t(i, "shown"),
                t(i, "onPanel"),
                t(i, "onControls"),
                t(i, "dragging"),
                t(i, "down"),
                f(i, "rested"),
                f(i, "sinceOver")
            )),
            "resize" => {
                let z = resize(&Drag {
                    rows: n(i, "rows"),
                    dy: f(i, "dy"),
                    row_height: f(i, "rowHeight"),
                    scale: f(i, "scale"),
                    collapsed: t(i, "collapsed"),
                    kept: n(i, "kept"),
                    top: eq(&s(i, "edge"), "n"),
                    open: n(i, "open"),
                    recent_drawn: n(i, "recentDrawn"),
                    recent_pool: n(i, "recentPool"),
                    recent_kept: n(i, "recentKept"),
                    recent_height: f(i, "recentHeight"),
                    head_height: f(i, "headHeight"),
                });
                json!({ "Rows": z.rows, "Recent": z.recent, "Steps": z.steps, "RecentSteps": z.recent_steps,
                    "Grow": z.grow })
            }
            "heightCap" => json!(height_cap(
                n(i, "top") as i32,
                screen(&i["area"]),
                f(i, "scale"),
                f(i, "floor"),
                get(i, "bottom").and_then(Value::as_i64).map(|b| b as i32)
            )),
            "placement" => {
                let screens: Vec<(Rect, bool)> = i["screens"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s0| (screen(s0), t(s0, "Primary")))
                    .collect();
                let xy = match (get(i, "x").and_then(Value::as_i64), get(i, "y").and_then(Value::as_i64)) {
                    (Some(x), Some(y)) => Some((x as i32, y as i32)),
                    _ => None,
                };
                let (x, y, moved) = placement(xy, n(i, "w") as i32, n(i, "h") as i32, &screens);
                json!({ "X": x, "Y": y, "Moved": moved })
            }
            "edgesRect" => {
                let r = edges_rect(rect(&i["panel"]), n(i, "out") as i32);
                json!([r.x, r.y, r.w, r.h])
            }
            "raisePlan" => raise_plan(n(i, "code")).map_or(Value::Null, |p| {
                json!({ "By": if p.by_name { "name" } else { "folder" }, "Seconds": p.seconds, "Words": p.words })
            }),
            "titleOn" => json!(title_on(&s(i, "title"), &s(i, "root"), &strings(get(i, "profiles")))),
            "windowExact" => {
                let wins: Vec<(isize, String)> = strings(get(i, "titles"))
                    .into_iter()
                    .map(|t| (0, t))
                    .collect();
                json!(window_exact(&s(i, "cwd"), &wins, &strings(get(i, "profiles"))))
            }
            "selectWindow" => {
                let wins: Vec<(isize, String)> = i["windows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| (n(w, "Handle") as isize, s(w, "Title")))
                    .collect();
                select_window(&s(i, "cwd"), &wins, &strings(get(i, "profiles")), &s(i, "name"))
                    .map_or(Value::Null, |h| json!(h))
            }
            "hotkey" => match parse_hotkey(&s(i, "text")) {
                Ok(None) => Value::Null,
                Ok(Some(h)) => json!({ "Mods": h.mods, "Vk": h.vk, "Text": h.text }),
                Err(e) => json!({ "error": e }),
            },
            "rowClock" => {
                let mut spec = row_clock(&i["row"]);
                spec.live = t(i, "live");
                json!(format_row_clock(&spec, n(i, "now")))
            }
            "rowWords" => json!(row_words(&i["row"])),
            "cardWords" => json!(card_words(&i["row"], &s(i, "what"))),
            "headNotices" => Value::Array(head_notices(&i["snap"], n(i, "now"), &utc)),
            "reloadNotice" => reload_notice(&i["reload"]),
            "sayWord" => json!(say_word(&s(i, "say"), &s(i, "tone"))),
            "compact" => {
                let (dot, text) = compact(&i["snap"]);
                json!({ "dot": dot, "text": text })
            }
            "more" => {
                let rows: Vec<&Value> = i["rest"].as_array().unwrap().iter().collect();
                json!(more_line(&rows))
            }
            "activeUsage" => Value::Array(
                active_usage(&i["snap"])
                    .iter()
                    .map(|u| json!(s(u, "provider")))
                    .collect(),
            ),
            "fullScreen" => json!(full_screen_state(n(i, "state") as i32)),
            "trayName" => json!(tray_name(&i["snap"])),
            "cardRow" => json!(card_row(&i["row"])),
            other => panic!("a case of kind {other}"),
        }
    }

    /// A number as the vectors write it: a whole one as an integer, so 84.0
    /// and 84 are one answer (ConvertTo-NvJson writes an integral double
    /// without its point).
    fn norm(v: &Value) -> Value {
        match v {
            Value::Number(x) if x.as_i64().is_none() && x.as_u64().is_none() => {
                let f = x.as_f64().unwrap_or(0.0);
                if f == f.trunc() && f.abs() < 9.0e15 {
                    json!(f as i64)
                } else {
                    v.clone()
                }
            }
            Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
            Value::Object(m) => {
                Value::Object(m.iter().map(|(k, x)| (k.clone(), norm(x))).collect())
            }
            _ => v.clone(),
        }
    }

    /// Every case answers what the PowerShell overlay answered, under both
    /// editions where they differ.
    #[test]
    fn every_panel_case_answers_as_powershell_did() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/overlay-panel.json");
        let bytes = std::fs::read(path).expect("native/vectors/overlay-panel.json");
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let file: Value = serde_json::from_slice(bytes).unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert!(cases.len() >= 100, "cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in cases {
            let name = c["name"].as_str().unwrap();
            // the bin's two-click ask is the WPF overlay's: this one deletes
            // by a swipe, so it has no Test-ChatOverlayDeleteArmed; nor does
            // it lock, so no New-ChatOverlayUnlockedHint
            if matches!(
                c["input"]["kind"].as_str(),
                Some("deleteArmed" | "unlocked")
            ) {
                continue;
            }
            let got = norm(&answer(&c["input"]));
            let wants: Vec<&Value> = match c.get("expect") {
                Some(w) => vec![w],
                // windowExact is the Desktop (5.1) answer: the open's child
                // was powershell.exe
                None if c["input"]["kind"] == "windowExact" => {
                    vec![&c["expectByEdition"]["Desktop"]]
                }
                None => c["expectByEdition"].as_object().unwrap().values().collect(),
            };
            for want in wants {
                if got != norm(want) {
                    bad.push(format!("{name}:\n  got  {got}\n  want {want}"));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "{} of {}:\n{}",
            bad.len(),
            cases.len(),
            bad.join("\n")
        );
    }

    /// The Rust host's service note is a STATUS notice whatever its tone:
    /// an outage (tone error) is not filed as ERROR, which would raise the
    /// red `!` box.
    #[test]
    fn a_service_note_is_status_even_with_tone_error() {
        for tone in ["error", "warn", "dim"] {
            let r = note_notice(
                &json!({ "kind": "service", "tone": tone, "text": "Claude Code: major outage" }),
                2,
            );
            assert_eq!(r["word"], "STATUS", "{tone}");
            assert_eq!(r["key"], "notice:service:2");
            assert_eq!(r["tone"], tone);
            assert_eq!(r["text"], "Claude Code: major outage");
        }
        // an error note of another kind is still the error
        let e = note_notice(&json!({ "kind": "x", "tone": "error", "text": "boom" }), 0);
        assert_eq!(e["word"], "ERROR");
        // and the marker row is among the header's, one per service note
        let snap = json!({ "header": { "notes": [
            { "kind": "service", "tone": "error", "text": "a" },
            { "kind": "service", "tone": "warn", "text": "b" },
        ] } });
        let rows = head_notices(&snap, 0, &utc);
        let keys: Vec<_> = rows.iter().map(|r| r["key"].as_str().unwrap()).collect();
        assert_eq!(keys, ["notice:service:0", "notice:service:1"]);
    }

    #[test]
    fn a_card_shape_traces_the_body_and_its_tail() {
        let (p, y) = card_shape(false, 40.0, 100.0).unwrap();
        assert_eq!(y, 40.0);
        assert!(p.starts_with("M 15.5 0.5 "), "{p}");
        assert!(p.contains("L 0.5 40 "), "the tip on the left: {p}");
        let (p, _) = card_shape(true, 2.0, 100.0).unwrap();
        assert!(p.contains("L 286.5 14 "), "held clear of the corner: {p}");
        assert!(card_shape(false, 0.0, 0.0).is_none());
    }

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1040);

    #[test]
    fn the_card_goes_right_of_the_panel_where_it_fits() {
        // the panel nearer the screen's right, its roomier side the left: the
        // card is still on the right while it fits there
        let panel = Rect::new(1000, 50, 300, 600);
        let row = Rect::new(1000, 200, 300, 36);
        assert!(room_left(panel, SCREEN));
        let at = card_placement(panel, row, (287, 150), SCREEN, 5, (0, 0));
        assert!(!at.left);
        assert_eq!((at.x, at.y), (1305, 200));
        // to the pixel: 1300 + 5 + 287 = 1592 of 1920; it fits up to 1920
        let edge = Rect::new(1920 - 5 - 287 - 300, 50, 300, 600);
        assert!(!card_left(edge, SCREEN, 287, 5, (0, 0)));
        let past = Rect::new(edge.x + 1, 50, 300, 600);
        assert!(card_left(past, SCREEN, 287, 5, (0, 0)));
    }

    #[test]
    fn a_box_is_moved_just_inside_the_area() {
        let area = Rect::new(0, 0, 1920, 1032);
        // inside: kept
        assert_eq!(inside(500, 100, 596, 468, area), (500, 100));
        // past the left and the bottom: in by as much
        assert_eq!(inside(-216, 800, 596, 468, area), (0, 1032 - 468));
        // past the right and the top
        assert_eq!(inside(1500, -20, 596, 468, area), (1920 - 596, 0));
        // bigger than the area: its top left in
        assert_eq!(inside(-5, -5, 3000, 2000, area), (0, 0));
    }

    #[test]
    fn the_card_goes_left_where_the_right_has_no_room() {
        let panel = Rect::new(1500, 50, 300, 600);
        let row = Rect::new(1500, 200, 300, 36);
        let at = card_placement(panel, row, (287, 150), SCREEN, 5, (0, 0));
        assert!(at.left);
        assert_eq!(at.x, 1500 - 5 - 287);
    }

    /// A ring at the screen's left edge keeps its place: the window is not
    /// moved to make room for the hint, which chip_layout does not carry and
    /// the chip draws from the ring's start, rightward.
    #[test]
    fn a_ring_flush_at_the_screens_left_edge_stays_on_its_tile() {
        let panel = Rect::new(0, 100, 136, 300);
        let ring = Rect::new(0, 129, 61, 20);
        let at = chip_layout(
            ring,
            ring,
            (0, 0),
            (0, 0),
            SCREEN,
            &[ring],
            Some(panel),
            5,
            None,
        )
        .unwrap();
        assert_eq!((at.x, at.y, at.name_at, at.out), (0, 129, Some((0, 0)), 0));
        assert!(!at.left);
    }

    #[test]
    fn a_cut_off_row_answers_by_its_auto_state() {
        let row = |kind: &str, state: &str| json!({ "kind": kind, "auto": { "state": state } });
        let ids = |r: &Value| {
            card_replies(r)
                .iter()
                .map(|x| (x.id, x.queued))
                .collect::<Vec<_>>()
        };
        // armed or due: the queued prompt, then the way out
        for st in ["armed", "due"] {
            let r = card_replies(&row("session", st));
            assert_eq!(
                ids(&row("session", st)),
                [("continue", true), ("dont", false)]
            );
            assert_eq!(r[0].text, chatq_core::jobstore::CONTINUE_TEXT);
            assert_eq!(r[1].text, "Don't continue");
        }
        // every state that can be continued by hand: one clickable continue
        for st in [
            "off", "never", "declined", "failed", "stopped", "far", "late", "ready",
        ] {
            assert_eq!(ids(&row("session", st)), [("continue", false)], "{st}");
        }
        // anything else, no auto, a row that is not a session: none
        assert!(card_replies(&row("session", "running")).is_empty());
        assert!(card_replies(&json!({ "kind": "session" })).is_empty());
        assert!(card_replies(&row("quest", "armed")).is_empty());
        // a cut-off chat open in no window (key "c:<id>") answers the same
        assert_eq!(
            ids(&json!({ "key": "c:abc", "kind": "cutoff", "auto": { "state": "late" } })),
            [("continue", false)]
        );
        assert_eq!(
            ids(&json!({ "key": "c:abc", "kind": "cutoff", "auto": { "state": "armed" } })),
            [("continue", true), ("dont", false)]
        );
    }

    /// The ask's, a reload's and a held task queue's answers are replies in
    /// their cards: the words of chip_actions, each with its tip.
    #[test]
    fn the_strips_and_a_held_queues_answers_are_replies() {
        let said = |r: Value| {
            card_replies(&r)
                .into_iter()
                .map(|x| {
                    assert!(!x.queued && !x.tip.is_empty(), "{}", x.id);
                    (x.id, x.text)
                })
                .collect::<Vec<_>>()
        };
        let two = |a: (&'static str, &str), b: (&'static str, &str)| {
            vec![(a.0, a.1.to_string()), (b.0, b.1.to_string())]
        };
        assert_eq!(
            said(json!({ "kind": "ask", "count": 3, "restart": 0, "titles": ["One"] })),
            two(("ask-go", "Continue 3"), ("ask-leave", "Leave them"))
        );
        assert_eq!(
            said(json!({ "kind": "reload", "window": "w" })),
            two(("reload-go", "Reload"), ("reload-later", "Later"))
        );
        assert_eq!(
            said(json!({ "kind": "reload", "state": "anyway" }))[0].1,
            "Reload anyway"
        );
        assert_eq!(
            said(json!({ "kind": "task", "status": "waiting" })),
            two(("task-go", "Go on"), ("task-clear", "Clear"))
        );
        assert!(card_replies(&json!({ "kind": "notice" })).is_empty());
    }

    /// A queued continue carries its send time when the row's auto has a
    /// clock time for it, and none for "next", "after #3" or a 529's wait.
    #[test]
    fn a_queued_reply_carries_its_send_time() {
        let at = |at: &str| {
            let r = json!({ "kind": "session", "auto": { "state": "armed", "at": at } });
            card_replies(&r)
                .into_iter()
                .map(|x| x.at)
                .collect::<Vec<_>>()
        };
        assert_eq!(at("10:31"), ["10:31", ""]);
        assert_eq!(at("Tue 10:31"), ["Tue 10:31", ""]);
        for none in ["next", "after #3", "when Claude is back", ""] {
            assert_eq!(at(none), ["", ""], "{none}");
        }
        let r = json!({ "kind": "session", "auto": { "state": "late", "at": "10:31" } });
        assert_eq!(card_replies(&r)[0].at, "", "not queued: no time");
    }

    #[test]
    fn the_chips_words_push_the_card_on_their_side_only() {
        let panel = Rect::new(1000, 50, 300, 600);
        let row = Rect::new(1000, 200, 300, 36);
        // words on the right, 84 out: the card is past them
        let at = card_placement(panel, row, (287, 150), SCREEN, 5, (0, 84));
        assert_eq!((at.left, at.x), (false, 1300 + 5 + 84));
        // words on the left: the card on the right keeps its 5
        let at = card_placement(panel, row, (287, 150), SCREEN, 5, (84, 0));
        assert_eq!((at.left, at.x), (false, 1305));
        // words that push it off the right put it on the left, past them
        let near = Rect::new(1500, 50, 300, 600);
        let at = card_placement(near, row, (287, 150), SCREEN, 5, (84, 84));
        assert_eq!((at.left, at.x), (true, 1500 - 5 - 84 - 287));
    }

    #[test]
    fn a_card_on_the_right_is_pulled_back_over_the_panels_margin() {
        let panel = Rect::new(1000, 50, 244, 244);
        let row = Rect::new(1000, 100, 244, 36);
        let at = card_placement(panel, row, (280, 100), SCREEN, 5, (0, 0));
        assert_eq!((at.left, at.x), (false, 1249));
        // 16 clear margin: the window starts 16 sooner, same row
        let pulled = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (0, 16));
        assert_eq!((pulled.x, pulled.y), (1233, at.y));
        assert!(!pulled.left);
        // no pull is the plain placement
        let none = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (0, 0));
        assert_eq!(none, at);
        // a card on the left is not pulled
        let near = Rect::new(1500, 50, 300, 600);
        let l = card_placement(near, row, (287, 150), SCREEN, 5, (0, 0));
        assert!(l.left);
        assert_eq!(
            card_placement_pulled(near, row, (287, 150), SCREEN, 5, (0, 0), (0, 16)),
            l
        );
        // nor one past the chip's words
        assert_eq!(
            card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 84), (0, 16)),
            card_placement(panel, row, (280, 100), SCREEN, 5, (0, 84))
        );
    }

    #[test]
    fn a_card_that_fits_on_the_right_once_pulled_stays_there() {
        // 5 short of the screen's right edge: plain, it goes left; with the
        // 16 it may take back, it fits on the right
        let panel = Rect::new(1396, 50, 244, 244);
        let row = Rect::new(1396, 100, 244, 36);
        let plain = card_placement(panel, row, (280, 100), SCREEN, 5, (0, 0));
        assert!(plain.left);
        let at = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (0, 16));
        assert_eq!((at.left, at.x), (false, 1640 + 5 - 16));
        // too little pull still goes left, as plain
        let short = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (0, 2));
        assert_eq!(short, plain);
    }

    #[test]
    fn a_card_on_the_left_is_pulled_over_the_room_left_of_the_art() {
        let panel = Rect::new(1500, 50, 244, 244);
        let row = Rect::new(1500, 100, 244, 36);
        let plain = card_placement(panel, row, (280, 100), SCREEN, 5, (0, 0));
        assert_eq!((plain.left, plain.x), (true, 1500 - 5 - 280));
        // 100 of room to take back: the window's right edge ends 95 into the
        // panel, not 5 short of it; same row, and the right's pull (16) does
        // not bring it back to the right, which it still has no room on
        let at = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (100, 16));
        assert_eq!((at.left, at.x, at.y), (true, 1500 - 5 + 100 - 280, plain.y));
        // no pull is the plain placement; so is a card that fits on the
        // right, whatever the left's pull
        let none = card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (0, 0), (0, 0));
        assert_eq!(none, plain);
        let wide = Rect::new(1000, 50, 244, 244);
        let r = card_placement(wide, row, (280, 100), SCREEN, 5, (0, 0));
        assert!(!r.left);
        assert_eq!(
            card_placement_pulled(wide, row, (280, 100), SCREEN, 5, (0, 0), (100, 0)),
            r
        );
        // nor one by the chip's words on the left
        assert_eq!(
            card_placement_pulled(panel, row, (280, 100), SCREEN, 5, (84, 0), (100, 0)),
            card_placement(panel, row, (280, 100), SCREEN, 5, (84, 0))
        );
    }

    #[test]
    fn a_card_that_fits_on_the_left_once_pulled_goes_there() {
        // 1100 wide, on neither side of a panel nearer the screen's left:
        // plain, it stays on the right, overhanging; with the 600 it may
        // take back it fits on the left
        let panel = Rect::new(600, 50, 244, 244);
        let row = Rect::new(600, 100, 244, 36);
        let size = (1100, 100);
        let plain = card_placement(panel, row, size, SCREEN, 5, (0, 0));
        assert!(!plain.left && !room_left(panel, SCREEN));
        let at = card_placement_pulled(panel, row, size, SCREEN, 5, (0, 0), (600, 0));
        assert_eq!((at.left, at.x), (true, 600 - 5 + 600 - 1100));
        // too little pull is as plain
        let short = card_placement_pulled(panel, row, size, SCREEN, 5, (0, 0), (100, 0));
        assert_eq!(short, plain);
    }

    #[test]
    fn a_card_that_fits_neither_side_takes_the_roomier() {
        let panel = Rect::new(10, 50, 1650, 600);
        let row = Rect::new(10, 200, 1650, 36);
        assert!(!card_left(panel, SCREEN, 337, 5, (0, 0)));
        let wide = Rect::new(250, 50, 1650, 600);
        assert!(card_left(wide, SCREEN, 337, 5, (0, 0)));
        let at = card_placement(wide, row, (337, 150), SCREEN, 5, (0, 0));
        assert_eq!((at.left, at.x), (true, 0));
    }

    /// The '+N more' line, which the vectors leave out: Update-ChatOverlayView
    /// builds it inline, not by a function of its own.
    #[test]
    fn the_more_line_counts_idle_and_queued() {
        let rest = [
            json!({"status": "idle"}),
            json!({"status": "Queued"}),
            json!({"status": "busy"}),
            json!({"status": "idle"}),
        ];
        let refs: Vec<&Value> = rest.iter().collect();
        assert_eq!(more_line(&refs), format!("+4 more {DOT} 2 idle, 1 queued"));
        assert_eq!(more_line(&refs[2..3]), "+1 more");
        let done = json!({ "kind": "task", "status": "idle", "exitCode": 0 });
        assert_eq!(more_line(&[&done]), "+1 more");
    }

    /// The tray's state, the most urgent count first (Update-ChatOverlayTray).
    #[test]
    fn the_tray_takes_the_most_urgent_state() {
        assert_eq!(
            tray_name(&json!({"counts": {"needsInput": 1, "cutOff": 2}})),
            "waiting"
        );
        assert_eq!(
            tray_name(&json!({"counts": {"cutOff": 2, "busy": 1}})),
            "cutoff"
        );
        assert_eq!(
            tray_name(&json!({"counts": {"busy": 1, "running": 1}})),
            "busy"
        );
        assert_eq!(tray_name(&json!({"counts": {"running": 1}})), "running");
        assert_eq!(tray_name(&json!({})), "idle");
    }

    /// The notes' strip stands above the panel, left edges together; under
    /// it where the screen's top is too near; where neither fits, on the
    /// side with more room, moved inside the screen.
    #[test]
    fn the_notes_stand_above_the_panel_or_under_it() {
        let screen = Rect::new(0, 0, 1000, 800);
        let panel = Rect::new(300, 200, 136, 300);
        assert_eq!(notes_placement(panel, (136, 40), screen, 4), (300, 156));
        // flush with the screen's top edge is still above
        let panel = Rect::new(300, 44, 136, 300);
        assert_eq!(notes_placement(panel, (136, 40), screen, 4), (300, 0));
        // a unit short, and it goes under
        let panel = Rect::new(300, 43, 136, 300);
        assert_eq!(notes_placement(panel, (136, 40), screen, 4), (300, 347));
        // under, to the screen's bottom edge exactly
        let panel = Rect::new(300, 10, 136, 746);
        assert_eq!(notes_placement(panel, (136, 40), screen, 4), (300, 760));
    }

    #[test]
    fn the_notes_with_no_room_take_the_roomier_side_inside_the_screen() {
        let screen = Rect::new(0, 0, 1000, 800);
        // more room above (30) than under (10): above, moved down in
        let panel = Rect::new(300, 30, 136, 760);
        assert_eq!(notes_placement(panel, (136, 60), screen, 4), (300, 0));
        // more room under: under, moved up in
        let panel = Rect::new(300, 10, 136, 760);
        assert_eq!(notes_placement(panel, (136, 60), screen, 4), (300, 740));
        // the left edge is held in the screen's too
        let panel = Rect::new(900, 200, 136, 300);
        assert_eq!(notes_placement(panel, (136, 40), screen, 4).0, 864);
    }
}
