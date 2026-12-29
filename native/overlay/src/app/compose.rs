// The hover card's message box (card/compose.rs draws it): what is typed for
// each chat, the tray's picks and files, and Send, which queues it as the
// console's does (console::send::send_whole) on a thread of its own.
//
// The words are the card scene's one input, laid over the box each time the
// card is laid out (compose_place). A click in the box gives the card's
// window the keyboard (win32::type_in); while the input has it the card is
// held open wherever the pointer goes, as nobody types under a pointer held
// still. Esc, a press on another of the overlay's windows, or another program
// coming to the front lets it go.
//
// A draft is kept by chat, not by row, so a chat that moves from the list to
// Recent keeps its own; in memory only. A picked file is read where it is
// until Send, which copies it to data/console/card first: the queue moves in
// what it is given. A pasted picture is written there at once.
//
// What is queued for the chat is counted on a line over the box, read from
// the queue on a thread, once a second while a card is up and only where its
// files changed. A click on the line opens the queue at that chat
// (app/dock.rs): the messages are seen to there alone.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::win32::RECT;
use chatq_overlay_collect::card::written;
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::queue::jobs_sig;
use chrono::{Local, NaiveDateTime};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::{App, CARD, PANEL, made_up, with_app};
use crate::card::compose::{BOX, Compose, PAD_X, PAD_Y, Pick, Row};
use crate::chip::Entry;
use crate::console::clip::{self, Clip};
use crate::console::compose::{mode_hint_with, permit_on, sandbox_hint};
use crate::console::model::when::convert_from_when;
use crate::console::queue::{self, Waiting};
use crate::console::send::{self, Outcome, SendReq};
use crate::model::{Rect, card_replies, eq, is_in, list, s};
use crate::scene::{self, Prim};
use crate::{kit, look, selflog};

type Choice = (&'static str, &'static str);
/// A row of the tray: its name, its id and its choices.
type Kind = (&'static str, &'static str, &'static [Choice]);

/// "" is the default of each row, never shown as a chip over the box.
const WHEN: [Choice; 7] = [
    ("", "Next in line"),
    ("turn", "In turn"),
    ("30m", "In 30 min"),
    ("1h", "In 1 h"),
    ("2h", "In 2 h"),
    ("5h", "In 5 h"),
    ("1d", "In 1 day"),
];
const SAME: Choice = ("", "Same as chat");
const MODES: [Choice; 6] = [
    SAME,
    ("default", "Default"),
    ("acceptEdits", "Accept edits"),
    ("auto", "Auto"),
    ("plan", "Plan"),
    ("bypassPermissions", "Bypass"),
];
const AGY_MODES: [Choice; 4] = [
    SAME,
    ("default", "Default"),
    ("acceptEdits", "Accept edits"),
    ("plan", "Plan"),
];
/// Copilot CLI's: the chat's own, `--plan`, `--allow-all-tools`.
const COPILOT_MODES: [Choice; 4] = [
    SAME,
    ("default", "Default"),
    ("plan", "Plan"),
    ("bypassPermissions", "Bypass"),
];
const SANDBOXES: [Choice; 4] = [
    SAME,
    ("read-only", "Read only"),
    ("workspace-write", "Workspace write"),
    ("danger-full-access", "Full access"),
];
const MODELS: [Choice; 4] = [
    SAME,
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];
/// The chat's own setting, kept as it is picked and not with a Send.
const AUTO: [Choice; 3] = [
    ("default", "Default"),
    ("always", "Always"),
    ("never", "Never"),
];

/// How long a send that went well is said under the box.
const SAID: Duration = Duration::from_secs(8);

/// How long a card the console asked for may take to come up with its box.
const WRITE_MAX: Duration = Duration::from_secs(10);

/// How old the queued messages' words may get with no file changed: a wait
/// ends by the clock too.
const QUEUE_HELD: Duration = Duration::from_secs(15);

/// What is written for one chat and not sent.
#[derive(Clone, Debug, Default)]
struct Draft {
    text: String,
    /// the request that could be answered as these words were begun, "" for
    /// none: only its answer they can be
    asked: String,
    tray: bool,
    /// the tray's row whose list is unfolded
    open: &'static str,
    when: &'static str,
    mode: &'static str,
    model: &'static str,
    hint: &'static str,
    /// auto-continue's choice for the chat, read as the tray unfolds
    auto: &'static str,
    files: Vec<PathBuf>,
    sending: bool,
    /// what the last send said, a warning or not, and when
    said: Option<(String, bool, Instant)>,
}

/// The message box's state between layouts.
#[derive(Default)]
pub(super) struct Typing {
    drafts: std::collections::HashMap<String, Draft>,
    /// the chat whose words the scene's input holds
    of: String,
    /// the input has the keyboard
    focused: bool,
    /// the file dialog is up, for this chat
    picking: bool,
    /// every queued message, and what they were read from and when
    waiting: Vec<Waiting>,
    read: Option<(String, Instant)>,
    reading: bool,
    /// the chat the console picked, whose card is to come up once the panel
    /// is back
    wanted: Option<(Value, Instant)>,
    /// that card is up since then, its box still to be given the keys
    owed: Option<Instant>,
}

/// The provider's name as the box says it, and its tray's rows less When.
fn provider_rows(provider: &str) -> (&'static str, Vec<Kind>) {
    if eq(provider, "codex") {
        ("Codex", vec![("Sandbox", "mode", &SANDBOXES)])
    } else if eq(provider, "antigravity") {
        ("Antigravity", vec![("Mode", "mode", &AGY_MODES)])
    } else if eq(provider, "copilotcli") {
        ("Copilot CLI", vec![("Mode", "mode", &COPILOT_MODES)])
    } else {
        (
            "Claude",
            vec![
                ("Mode", "mode", &MODES),
                ("Model", "model", &MODELS),
                ("Auto-continue", "auto", &AUTO),
            ],
        )
    }
}

/// What a mode picked for a Copilot CLI chat means: Claude's words name
/// modes it has not, and there is no permit bridge to the phone.
fn copilot_hint(mode: &str) -> &'static str {
    match mode {
        "default" => "anything that would ask is denied unattended - Bypass lets it act",
        "plan" => "plan mode stops at a plan",
        "bypassPermissions" => "bypassPermissions runs everything without asking",
        _ => "",
    }
}

/// The chat a row's box writes to, None for a row that has none: a gauge, a
/// notice, a task, a new chat, or a row a scene made up.
pub(super) fn chat_of(row: &Value) -> Option<String> {
    let id = s(row, "sessionId");
    (is_in(&s(row, "kind"), &["session", "cutoff", "recent", "job"])
        && !id.is_empty()
        && !made_up(&s(row, "key")))
    .then(|| chat_key(&s(row, "provider"), &id))
}

/// A chat by its provider, "" for Claude as an old job has it, and session.
fn chat_key(provider: &str, session: &str) -> String {
    let p = if provider.is_empty() {
        "claude"
    } else {
        provider
    };
    format!("{p}:{session}").to_lowercase()
}

/// What Send is given for `d`, written to `row`'s chat at `now`.
fn request(row: &Value, d: &Draft, now: NaiveDateTime) -> Result<SendReq, String> {
    let (when, value) = match d.when {
        "" => ("next", ""),
        "turn" => ("turn", ""),
        v => ("in", v),
    };
    let plan = convert_from_when(when, value, now);
    if let Some(e) = plan.error {
        return Err(e);
    }
    Ok(SendReq {
        id: s(row, "sessionId"),
        provider: s(row, "provider"),
        path: s(row, "path"),
        cwd: s(row, "cwd"),
        title: s(row, "title"),
        prompt: d.text.clone(),
        mode: d.mode.into(),
        model: d.model.into(),
        not_before: plan.not_before.map(send::instant_of),
        first: plan.first,
        send_now: plan.send_now,
        ..SendReq::default()
    })
}

/// A new folder under `root`, unlike any other of this run or an earlier one.
fn new_dir(root: &Path) -> std::io::Result<PathBuf> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let dir = root.join(format!("{}-{n}", crate::ui::epoch_ms()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Each of `files` copied under `root`, each in a folder of its own so that
/// it keeps its name; the first that cannot be is the refusal.
fn copied(root: &Path, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = Vec::new();
    for f in files {
        let one = || -> std::io::Result<PathBuf> {
            let to = new_dir(root)?.join(f.file_name().unwrap_or_default());
            std::fs::copy(f, &to)?;
            Ok(to)
        };
        match one() {
            Ok(to) => out.push(to),
            Err(e) => {
                drop_copies(&out);
                return Err(format!("{} could not be copied: {e}", name(f)));
            }
        }
    }
    Ok(out)
}

/// The copies gone, with the folder each has of its own.
fn drop_copies(files: &[PathBuf]) {
    for d in files.iter().filter_map(|f| f.parent()) {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn name(p: &Path) -> String {
    p.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The send itself, on its own thread: the files copied, the job written,
/// the watcher asked. What it came to, and why the watcher was not reached.
fn deliver(
    paths: &OverlayPaths,
    root: &Path,
    mut req: SendReq,
    files: &[PathBuf],
) -> (Outcome, Option<String>) {
    let copies = match copied(root, files) {
        Ok(c) => c,
        Err(e) => return (Outcome::refused(e), None),
    };
    req.files = copies
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    let o = send::send_whole(paths, &req);
    drop_copies(&copies);
    let late = o
        .wake
        .as_deref()
        .and_then(|w| send::wake_watcher(&paths.core, w));
    (o, late)
}

impl App {
    /// Where the box's files are kept until they are sent.
    fn compose_root(&self) -> PathBuf {
        self.data.join("console").join("card")
    }

    /// What an earlier run left of files not sent: gone.
    pub(super) fn compose_sweep(&self) {
        let _ = std::fs::remove_dir_all(self.compose_root());
    }

    /// The box of `row`'s card; None for a row with no chat to write to.
    pub(super) fn compose_view(&self, row: &Value) -> Option<Compose> {
        let chat = chat_of(row)?;
        let none = Draft::default();
        let d = self.typing.drafts.get(&chat).unwrap_or(&none);
        let (who, kinds) = provider_rows(&s(row, "provider"));
        let mut rows = vec![("When", "when", &WHEN[..])];
        rows.extend(kinds);
        // the continue auto-continue queued is what a cut-off chat's card
        // already shows as its answer: not counted again
        let answered = card_replies(row).iter().any(|r| r.id == "dont");
        let mut waits = self
            .typing
            .waiting
            .iter()
            .filter(|w| chat_key(&w.provider, &w.session) == chat && !(w.auto && answered));
        let queued = waits
            .next()
            .map_or_else(String::new, |first| match waits.count() {
                0 => format!("1 queued \u{B7} {}", first.says),
                more => format!("{} queued \u{B7} next {}", more + 1, first.says),
            });
        let on = |id: &str| match id {
            "when" => d.when,
            "mode" => d.mode,
            "auto" if d.auto.is_empty() => "default",
            "auto" => d.auto,
            _ => d.model,
        };
        let picked = rows
            .iter()
            .filter(|(_, id, _)| *id != "auto" && !on(id).is_empty())
            .filter_map(|(_, id, cs)| cs.iter().find(|c| c.0 == on(id)).map(|c| c.1))
            .collect();
        let rows = rows
            .iter()
            .map(|(name, id, cs)| Row {
                name,
                id,
                open: d.open == *id,
                picks: cs
                    .iter()
                    .map(|&(value, label)| Pick {
                        value,
                        label,
                        on: value == on(id),
                    })
                    .collect(),
            })
            .collect();
        Some(Compose {
            to: if self.choice_open(&chat) {
                "Or type another answer".into()
            } else {
                format!("Message {who}")
            },
            text: d.text.clone(),
            focused: self.typing.focused,
            tray: d.tray,
            rows,
            picked,
            hint: d.hint.into(),
            files: d.files.iter().map(|f| name(f)).collect(),
            queued,
            sending: d.sending,
            said: d
                .said
                .as_ref()
                .filter(|(_, warn, at)| *warn || at.elapsed() < SAID)
                .map(|(t, w, _)| (t.clone(), *w)),
        })
    }

    /// The chat of the card up now.
    fn compose_chat(&self) -> Option<String> {
        chat_of(&self.chip.entry.as_ref()?.row)
    }

    /// The card laid out: the input over its box, holding that chat's words,
    /// and the box the one place whose click gives the window the keyboard.
    pub(super) fn compose_place(&mut self, prims: &[Prim]) {
        let mark = prims.iter().find(|p| p.kind == 3 && p.id == BOX);
        let chat = self.compose_chat().filter(|_| mark.is_some());
        if let Some(chat) = chat.filter(|c| *c != self.typing.of) {
            let text = self.typing.drafts.get(&chat).map_or("", |d| &d.text);
            self.scenes[CARD].set_ed_text(text.into());
            self.typing.of = chat;
            self.compose_poll();
        }
        let at = mark.map(|p| {
            let (px, py) = (PAD_X as f32, PAD_Y as f32);
            let r = [p.x + px, p.y + py, p.w - 2.0 * px, p.h - 2.0 * py];
            (r.map(f64::from), p.opacity)
        });
        let look = if self.hud_shown {
            look::hud_card()
        } else {
            self.look()
        };
        let accent = look.argb("project") & 0x00FF_FFFF;
        scene::show_input(
            &self.scenes[CARD],
            at,
            look.argb("text"),
            0x5500_0000 | accent,
        );
        if self.started {
            let px = self.scenes[CARD].window().scale_factor();
            let r = |v: f32| (v * px).round() as i32;
            let b = mark.map(|p| RECT {
                left: r(p.x),
                top: r(p.y),
                right: r(p.x + p.w),
                bottom: r(p.y + p.h),
            });
            crate::win32::type_in(self.h(CARD), b);
        }
    }

    /// The card is held open: someone writes in it, or picks a file for it.
    pub(super) fn compose_holds(&self) -> bool {
        self.typing.focused || self.typing.picking || self.write_owed()
    }

    /// A card the console asked for is on its way: held though the pointer is
    /// nowhere near it.
    pub(super) fn write_owed(&self) -> bool {
        self.typing.owed.is_some()
    }

    /// `write`: the console's pick (its row in console-write.json) gets its
    /// card, the keys in its box, as soon as the panel shows.
    pub(super) fn write_asked(&mut self) {
        let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
        let Some(row) = written(&paths).filter(|r| chat_of(r).is_some()) else {
            selflog::line("card: write: no chat in console-write.json");
            return;
        };
        self.typing.wanted = Some((row, Instant::now()));
        self.write_tick();
    }

    /// The console's pick, looked at each second: its card brought up once
    /// the panel shows, unfolded so its row can be drawn, then its box given
    /// the keys once it is drawn. The chat's own row where the panel has one,
    /// wherever that is drawn; else the card stands at the panel's top.
    pub(super) fn write_tick(&mut self) {
        if let Some((_, at)) = &self.typing.wanted
            && at.elapsed() >= WRITE_MAX
        {
            selflog::line("card: write: the panel did not come back");
            self.typing.wanted = None;
        }
        // hidden by hand: the pick asks for it
        if self.typing.wanted.is_some() && self.st.hidden && !self.host.closing {
            self.set_hidden(false);
        }
        // folded, in either view: no chat has a row for the card to stand by
        if self.typing.wanted.is_some() && self.st.collapsed && !self.host.closing {
            self.set_collapsed(false);
        }
        if self.shown
            && let Some((row, _)) = self.typing.wanted.take()
        {
            let chat = chat_of(&row);
            let row = ["rows", "recent", "recentMore"]
                .into_iter()
                .flat_map(|k| list(&self.snap, k))
                .find(|r| chat_of(r) == chat)
                .cloned()
                .unwrap_or(row);
            let key = s(&row, "key");
            let top = Rect {
                h: (24.0 * self.px()) as i32,
                ..self.rect
            };
            let e = self
                .entries()
                .into_iter()
                .find(|e| eq(&e.key, &key))
                .unwrap_or(Entry {
                    key,
                    row,
                    rect: top,
                    tile: None,
                    quest: false,
                });
            self.hide_chip();
            self.typing.owed = Some(Instant::now());
            self.chip.show(&e, self.ms());
            self.layout(self.pos[PANEL]);
            self.card_tick();
            self.card_open();
            self.layout(self.pos[PANEL]);
            self.wake();
        }
        self.write_keys();
    }

    /// The box the console's pick is owed the keys of: given them once it is
    /// laid out, which waits for the host's answer to its card.
    pub(super) fn write_keys(&mut self) {
        let Some(at) = self.typing.owed else { return };
        let chat = self.compose_chat();
        if at.elapsed() >= WRITE_MAX || chat.is_none() {
            self.typing.owed = None;
        } else if self.card_up && chat.is_some_and(|c| c == self.typing.of) {
            self.typing.owed = None;
            if self.started {
                kit::sys::bring_forward(self.h(CARD), crate::open::nofront());
            }
            self.scenes[CARD].invoke_ed_take();
        }
    }

    /// The input took the keyboard or lost it.
    pub(super) fn compose_focus(&mut self, on: bool) {
        if self.typing.focused == on {
            return;
        }
        self.typing.focused = on;
        if on {
            // F, R, Z and X are letters now
            self.card_shortcuts(false);
        }
        self.layout(self.pos[PANEL]);
    }

    /// The keyboard let go: the card goes as any does once the pointer is off.
    pub(super) fn compose_leave(&mut self) {
        if self.typing.focused {
            self.scenes[CARD].invoke_ed_leave();
            self.compose_focus(false);
        }
    }

    /// Another window is in front: the keyboard is let go, but for the file
    /// dialog's, which hands it back as it closes.
    pub(super) fn compose_deactivated(&mut self) {
        if !self.typing.picking {
            self.compose_leave();
        }
    }

    /// The card is going (App::hide_chip): as [App::compose_leave], with no
    /// layout, which the caller is in or does next.
    pub(super) fn compose_leave_now(&mut self) {
        if std::mem::take(&mut self.typing.focused) {
            self.scenes[CARD].invoke_ed_leave();
        }
        self.compose_place(&[]);
    }

    /// The words in the input changed.
    pub(super) fn compose_edited(&mut self) {
        let text = self.scenes[CARD].get_ed_text().to_string();
        let asked = self.choice_rid(&self.typing.of).map(String::from);
        let d = self
            .typing
            .drafts
            .entry(self.typing.of.clone())
            .or_default();
        if d.text.is_empty() {
            d.asked = asked.unwrap_or_default();
        }
        d.text = text;
        d.said = None;
        self.layout(self.pos[PANEL]);
    }

    /// A key the input asks about first; whether it was taken.
    pub(super) fn compose_key(&mut self, key: &str) -> bool {
        match key {
            "send" => self.compose_send(),
            "escape" => self.compose_leave(),
            "paste" => return self.compose_paste(),
            _ => return false,
        }
        true
    }

    /// A part of the box clicked, by its hit's id.
    pub(super) fn compose_click(&mut self, id: &str) {
        self.hide_tip();
        let Some(chat) = self.compose_chat() else {
            return;
        };
        let what = id.strip_prefix("compose:").unwrap_or(id);
        if what == "send" {
            return self.compose_send();
        }
        if what == "files" {
            return self.compose_pick_files(chat);
        }
        let of = |k: &str| {
            self.chip
                .entry
                .as_ref()
                .map_or_else(String::new, |e| s(&e.row, k))
        };
        let (provider, session) = (of("provider"), of("sessionId"));
        if what == "queued" {
            return self.queue_open(Some(&session));
        }
        if let Some(v) = what.strip_prefix("pick:auto:") {
            let title = of("title");
            return self.compose_auto(chat, session, title, v);
        }
        let permit = what.starts_with("pick:mode:") && permit_on(&self.data);
        let root = self.compose_root();
        let core = OverlayPaths::from_data(&self.data.to_string_lossy()).core;
        let d = self.typing.drafts.entry(chat).or_default();
        if what == "plus" {
            d.tray = !d.tray;
            d.open = "";
            if d.tray {
                d.auto = send::auto_now(&core, &session);
            }
        } else if let Some(which) = what.strip_prefix("open:") {
            let (_, kinds) = provider_rows(&provider);
            let ids = kinds.iter().map(|k| k.1).chain(["when"]);
            let id = ids.into_iter().find(|i| *i == which).unwrap_or("");
            d.open = if d.open == id { "" } else { id };
        } else if let Some(i) = what.strip_prefix("unfile:").and_then(|i| i.parse().ok()) {
            if i < d.files.len() {
                let f = d.files.remove(i);
                if f.starts_with(&root) {
                    drop_copies(&[f]);
                }
            }
        } else if let Some((which, value)) =
            what.strip_prefix("pick:").and_then(|p| p.split_once(':'))
        {
            let (_, kinds) = provider_rows(&provider);
            let choices = if which == "when" {
                &WHEN[..]
            } else {
                kinds.iter().find(|k| k.1 == which).map_or(&[][..], |k| k.2)
            };
            let Some(&(value, _)) = choices.iter().find(|c| c.0 == value) else {
                return;
            };
            d.open = "";
            match which {
                "when" => d.when = value,
                "model" => d.model = value,
                _ => {
                    d.mode = value;
                    d.hint = if eq(&provider, "codex") {
                        sandbox_hint(value)
                    } else if eq(&provider, "copilotcli") {
                        copilot_hint(value)
                    } else {
                        mode_hint_with(value, permit).unwrap_or("")
                    };
                }
            }
        }
        self.layout(self.pos[PANEL]);
    }

    /// Auto-continue's choice for the chat, kept at once, on a thread.
    fn compose_auto(&mut self, chat: String, session: String, title: String, value: &str) {
        let d = self.typing.drafts.entry(chat.clone()).or_default();
        d.open = "";
        let Some(&(value, _)) = AUTO.iter().find(|c| c.0 == value) else {
            return;
        };
        let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
        std::thread::spawn(move || {
            let o = send::auto_whole(&paths, &session, &title, value);
            let late = o
                .wake
                .as_deref()
                .and_then(|w| send::wake_watcher(&paths.core, w));
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |a| a.compose_autoed(&chat, value, o, late));
            });
        });
        self.layout(self.pos[PANEL]);
    }

    /// The choice kept, or why it is not.
    fn compose_autoed(
        &mut self,
        chat: &str,
        value: &'static str,
        o: Outcome,
        late: Option<String>,
    ) {
        let d = self.typing.drafts.entry(chat.to_string()).or_default();
        if o.done {
            d.auto = value;
        }
        let warn = o.tone == "warn" || late.is_some();
        d.said = Some((late.unwrap_or(o.text), warn, Instant::now()));
        self.layout(self.pos[PANEL]);
    }

    /// Whether the box's words would answer `chat`'s question: it can be
    /// answered now, they were begun while it could, and nothing picked makes
    /// them a message to queue.
    pub(super) fn box_answers(&self, chat: &str) -> bool {
        let Some(rid) = self.choice_rid(chat) else {
            return false;
        };
        self.typing.drafts.get(chat).is_none_or(|d| {
            (d.text.is_empty() || d.asked == rid)
                && d.files.is_empty()
                && d.when.is_empty()
                && d.mode.is_empty()
                && d.model.is_empty()
        })
    }

    /// A typed answer not taken: its words back in the box, if nothing was
    /// written there since.
    pub(super) fn compose_restore(&mut self, chat: &str, text: String, rid: String) {
        let d = self.typing.drafts.entry(chat.to_string()).or_default();
        if !d.text.is_empty() {
            return;
        }
        d.asked = rid;
        if self.typing.of == chat {
            self.scenes[CARD].set_ed_text(text.as_str().into());
        }
        d.text = text;
    }

    /// [App::box_answers] for the card up: what a driven run's Send is
    /// refused by, the drive being a file in data/.
    pub(super) fn send_answers(&self) -> bool {
        self.compose_chat().is_some_and(|c| self.box_answers(&c))
    }

    /// The box's words given as the answer: emptied once written.
    fn compose_answer(&mut self, chat: &str) {
        let Some(d) = self.typing.drafts.get(chat) else {
            return;
        };
        let text = d.text.trim().to_string();
        let got = self.choice_typed(chat, &text);
        let d = self.typing.drafts.entry(chat.to_string()).or_default();
        d.said = None;
        match got {
            Ok(true) => {
                d.text.clear();
                if self.typing.of == chat {
                    self.scenes[CARD].set_ed_text("".into());
                }
            }
            // why it was not written is under the choices
            Ok(false) => {}
            Err(why) => d.said = Some((why.to_string(), true, Instant::now())),
        }
        self.layout(self.pos[PANEL]);
    }

    /// Send: the words, the picks and the files queued for the card's chat.
    /// One at a time over all the cards, as the console's; nothing is sent
    /// for an empty box.
    fn compose_send(&mut self) {
        let Some(row) = self.chip.entry.as_ref().map(|e| e.row.clone()) else {
            return;
        };
        let Some(chat) = chat_of(&row) else {
            return;
        };
        let typed = |d: &Draft| !d.text.trim().is_empty() && !d.sending;
        if self.box_answers(&chat) && self.typing.drafts.get(&chat).is_some_and(typed) {
            return self.compose_answer(&chat);
        }
        let busy = self.typing.drafts.values().any(|d| d.sending);
        let Some(d) = self.typing.drafts.get_mut(&chat) else {
            return;
        };
        if d.text.trim().is_empty() || d.sending {
            return;
        }
        let req = if busy {
            Err("another message is still being sent - a moment".to_string())
        } else {
            request(&row, d, Local::now().naive_local())
        };
        match req {
            Err(e) => d.said = Some((e, true, Instant::now())),
            Ok(req) => {
                d.sending = true;
                d.said = None;
                let (text, files) = (d.text.clone(), d.files.clone());
                let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
                let root = self.compose_root();
                selflog::line(&format!("card: send: {} file(s)", files.len()));
                std::thread::spawn(move || {
                    let (o, late) = deliver(&paths, &root, req, &files);
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(move |a| a.compose_sent(&chat, &text, &files, o, late));
                    });
                });
            }
        }
        self.layout(self.pos[PANEL]);
    }

    /// A send done. Queued, the box is emptied and the picks are the default
    /// again - but for what was typed or added meanwhile; refused, all stays,
    /// with why.
    fn compose_sent(
        &mut self,
        chat: &str,
        text: &str,
        files: &[PathBuf],
        o: Outcome,
        late: Option<String>,
    ) {
        selflog::line(&format!("card: send: done {}", o.done));
        let root = self.compose_root();
        let d = self.typing.drafts.entry(chat.to_string()).or_default();
        d.sending = false;
        if o.done {
            let mut left = Draft {
                tray: d.tray,
                auto: d.auto,
                ..Draft::default()
            };
            if d.text != text {
                left.text = std::mem::take(&mut d.text);
            }
            left.files = d
                .files
                .iter()
                .filter(|f| !files.contains(f))
                .cloned()
                .collect();
            let pasted: Vec<_> = files
                .iter()
                .filter(|f| f.starts_with(&root))
                .cloned()
                .collect();
            drop_copies(&pasted);
            *d = left;
        }
        let warn = o.tone == "warn" || late.is_some();
        d.said = Some((late.unwrap_or(o.text), warn, Instant::now()));
        if o.done && d.text.is_empty() && self.typing.of == chat {
            self.scenes[CARD].set_ed_text("".into());
        }
        self.compose_poll();
        self.layout(self.pos[PANEL]);
    }

    /// The queue asked for its waiting messages, on a thread: on each second
    /// a card with a box is up, as it comes up, and after each write.
    pub(super) fn compose_poll(&mut self) {
        if !self.started || !self.card_up || self.typing.reading || self.compose_chat().is_none() {
            return;
        }
        self.typing.reading = true;
        let had = self
            .typing
            .read
            .clone()
            .filter(|r| r.1.elapsed() < QUEUE_HELD)
            .map(|r| r.0);
        let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
        std::thread::spawn(move || {
            // looked at before the read: what lands between is read next time
            let sig = jobs_sig(&paths.core.queue_dir());
            let got = (had.as_ref() != Some(&sig)).then(|| (sig, queue::waiting(&paths)));
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |a| {
                    a.typing.reading = false;
                    if let Some((sig, w)) = got {
                        a.typing.read = Some((sig, Instant::now()));
                        a.compose_waiting(w);
                    }
                });
            });
        });
    }

    /// The queued messages as they are now.
    fn compose_waiting(&mut self, w: Vec<Waiting>) {
        if self.typing.waiting != w {
            self.typing.waiting = w;
            self.layout(self.pos[PANEL]);
        }
    }

    /// Files to go with `chat`'s message: a folder is turned away.
    fn compose_add(&mut self, chat: &str, files: Vec<PathBuf>) {
        let d = self.typing.drafts.entry(chat.to_string()).or_default();
        for f in files {
            if f.is_dir() {
                let e = format!("{} is a folder - only files go with a message", name(&f));
                d.said = Some((e, true, Instant::now()));
            } else if !d.files.contains(&f) {
                d.files.push(f);
            }
        }
        self.layout(self.pos[PANEL]);
    }

    /// The file dialog, on a thread as it runs a loop of its own; the card is
    /// held open under it.
    fn compose_pick_files(&mut self, chat: String) {
        if self.typing.picking || !self.started {
            return;
        }
        self.typing.picking = true;
        let owner = self.h(CARD).0 as isize;
        std::thread::spawn(move || {
            let got = kit::sys::pick_files(Some(owner), "Add files to the message");
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |a| {
                    a.typing.picking = false;
                    match got {
                        Ok(files) => a.compose_add(&chat, files),
                        Err(e) => selflog::line(&format!("card: file dialog: {e}")),
                    }
                });
            });
        });
    }

    /// Ctrl+V: files and a picture go with the message; text is the input's
    /// own to paste. Whether it was taken.
    fn compose_paste(&mut self) -> bool {
        let Some(chat) = self.compose_chat().filter(|_| self.started) else {
            return false;
        };
        let png = match crate::console::sys::read_clipboard(self.h(CARD)) {
            Ok(Clip::Files(f)) => {
                self.compose_add(&chat, f);
                return true;
            }
            Ok(Clip::Png(b)) => Ok(b),
            Ok(Clip::Dib(b)) => clip::dib_to_png(&b),
            Ok(Clip::Text | Clip::Nothing) => return false,
            Err(e) => {
                selflog::line(&format!("card: clipboard: {e}"));
                return false;
            }
        };
        let root = self.compose_root();
        let kept = png.and_then(|b| {
            let write = || -> std::io::Result<PathBuf> {
                let to = new_dir(&root)?.join("clip.png");
                std::fs::write(&to, b)?;
                Ok(to)
            };
            write().map_err(|e| e.to_string())
        });
        match kept {
            Ok(f) => self.compose_add(&chat, vec![f]),
            Err(e) => {
                let d = self.typing.drafts.entry(chat).or_default();
                let e = format!("the picture could not be kept: {e}");
                d.said = Some((e, true, Instant::now()));
                self.layout(self.pos[PANEL]);
            }
        }
        true
    }

    /// The box as a driven run reads it (App::drawn).
    pub(super) fn compose_drawn(&self) -> Value {
        let Some(c) = self
            .chip
            .entry
            .as_ref()
            .and_then(|e| self.compose_view(&e.row))
        else {
            return Value::Null;
        };
        json!({
            "text": c.text, "focused": c.focused, "tray": c.tray,
            "picked": c.picked, "files": c.files, "sending": c.sending,
            "said": c.said.map_or(String::new(), |t| t.0),
            "queued": c.queued,
        })
    }

    /// `type <words>` of a driven run: as if they were typed in the box.
    pub(super) fn compose_type(&mut self, text: &str) {
        if self.compose_chat().is_some_and(|c| c == self.typing.of) {
            self.scenes[CARD].set_ed_text(text.into());
            self.compose_edited();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::card::compose::QUEUED;

    /// A card says a mode in the words the box offers it in.
    #[test]
    fn a_cards_mode_words_are_the_boxs() {
        use chatq_core::provider::Cli;
        for (cli, offered) in [
            (Cli::Claude, &MODES[..]),
            (Cli::Codex, &SANDBOXES[..]),
            (Cli::Antigravity, &AGY_MODES[..]),
            (Cli::CopilotCli, &COPILOT_MODES[..]),
        ] {
            for &(word, label) in &offered[1..] {
                let said = cli.mode_said(word, false).map(|m| m.word);
                // Antigravity's default is the user's own preset: not said
                let want = (cli != Cli::Antigravity || word != "default").then_some(label);
                assert_eq!(said.as_deref(), want, "{cli:?} {word}");
            }
        }
    }

    fn row(key: &str, provider: &str) -> Value {
        json!({ "key": key, "kind": "session", "provider": provider, "status": "idle",
            "sessionId": format!("ID-{key}"), "cwd": "C:/w", "title": "Fix the build" })
    }

    /// The card's row, as a rest on it leaves the chip.
    fn on(a: &mut App, r: Value) {
        a.chip.entry = Some(crate::chip::Entry {
            key: s(&r, "key"),
            row: r,
            rect: crate::model::Rect::new(0, 0, 10, 10),
            tile: None,
            quest: false,
        });
    }

    fn mark() -> Vec<Prim> {
        vec![scene::hit(BOX, 0.0, 0.0, 100.0, 24.0, 0.0, scene::TEXT, 0)]
    }

    #[test]
    fn a_box_is_a_chats_alone() {
        assert_eq!(
            chat_of(&row("s:1", "Claude")).as_deref(),
            Some("claude:id-s:1")
        );
        assert_eq!(
            chat_of(&json!({ "key": "usage:claude", "kind": "usage" })),
            None
        );
        let mut r = row("s:1", "claude");
        r["sessionId"] = json!("");
        assert_eq!(chat_of(&r), None, "no session yet");
        assert_eq!(chat_of(&row("demo:1", "claude")), None);
    }

    /// The default sends next, in the chat's own mode and model; the picks
    /// go as the console's do.
    #[test]
    fn a_draft_becomes_the_consoles_request() {
        let now = Local::now().naive_local();
        let mut d = Draft {
            text: "go on".into(),
            ..Draft::default()
        };
        let q = request(&row("s:1", "claude"), &d, now).unwrap();
        assert_eq!((q.id.as_str(), q.prompt.as_str()), ("ID-s:1", "go on"));
        assert!(q.first && q.send_now && q.not_before.is_none());
        assert!(q.mode.is_empty() && q.model.is_empty() && !q.new_chat);
        d.when = "turn";
        let q = request(&row("s:1", "claude"), &d, now).unwrap();
        assert!(!q.first && !q.send_now && q.not_before.is_none());
        for (v, _) in &WHEN[2..] {
            d.when = v;
            let q = request(&row("s:1", "claude"), &d, now).unwrap();
            assert!(q.not_before.is_some() && !q.first, "{v}");
        }
        d.model = "opus";
        d.mode = "plan";
        let q = request(&row("s:1", "claude"), &d, now).unwrap();
        assert_eq!((q.mode.as_str(), q.model.as_str()), ("plan", "opus"));
    }

    /// Each provider's tray has what it takes, and "Opus" shows only once
    /// it is picked.
    #[test]
    fn the_tray_is_the_providers_and_a_default_is_no_chip() {
        let mut a = super::super::test_app("compose-tray");
        let names = |a: &App, r: &Value| -> Vec<&'static str> {
            let c = a.compose_view(r).unwrap();
            c.rows.iter().map(|r| r.name).collect()
        };
        let r = row("s:1", "claude");
        assert_eq!(names(&a, &r), ["When", "Mode", "Model", "Auto-continue"]);
        assert_eq!(names(&a, &row("s:2", "codex")), ["When", "Sandbox"]);
        assert_eq!(names(&a, &row("s:3", "antigravity")), ["When", "Mode"]);
        assert_eq!(names(&a, &row("s:4", "copilotcli")), ["When", "Mode"]);
        assert!(a.compose_view(&r).unwrap().picked.is_empty());
        on(&mut a, r.clone());
        let open = |a: &App| -> Vec<&'static str> {
            let c = a.compose_view(&row("s:1", "claude")).unwrap();
            c.rows.iter().filter(|r| r.open).map(|r| r.id).collect()
        };
        a.compose_click("compose:open:when");
        a.compose_click("compose:open:model");
        assert_eq!(open(&a), ["model"], "one list at a time");
        a.compose_click("compose:pick:model:opus");
        assert!(open(&a).is_empty(), "a pick folds its list");
        a.compose_click("compose:open:mode");
        a.compose_click("compose:open:mode");
        assert!(open(&a).is_empty(), "so does a second click");
        a.compose_click("compose:pick:mode:plan");
        a.compose_click("compose:pick:mode:nonsense");
        let c = a.compose_view(&r).unwrap();
        assert_eq!(c.picked, ["Plan", "Opus"]);
        assert!(c.hint.contains("plan mode"), "{}", c.hint);
        a.compose_click("compose:pick:model:");
        assert_eq!(a.compose_view(&r).unwrap().picked, ["Plan"]);
    }

    /// A Copilot CLI chat's box is its own, not Claude's, and its Send is a
    /// job for that provider into the row's chat.
    #[test]
    fn a_copilot_cli_box_names_it_and_sends_to_it() {
        let mut a = super::super::test_app("compose-copilot");
        let mut r = row("s:1", "copilotcli");
        r["path"] = json!("C:/c/events.jsonl");
        let c = a.compose_view(&r).unwrap();
        assert_eq!(c.to, "Message Copilot CLI");
        let modes: Vec<&str> = c.rows[1].picks.iter().map(|p| p.value).collect();
        assert_eq!(modes, ["", "default", "plan", "bypassPermissions"]);
        on(&mut a, r.clone());
        a.compose_click("compose:pick:mode:default");
        assert!(
            a.compose_view(&r)
                .unwrap()
                .hint
                .contains("Bypass lets it act")
        );
        let d = Draft {
            text: "go on".into(),
            mode: "plan",
            ..Draft::default()
        };
        let q = request(&r, &d, Local::now().naive_local()).unwrap();
        assert_eq!(
            (q.provider.as_str(), q.id.as_str(), q.mode.as_str()),
            ("copilotcli", "ID-s:1", "plan")
        );
        assert_eq!(
            (q.path.as_str(), q.cwd.as_str()),
            ("C:/c/events.jsonl", "C:/w")
        );
    }

    /// Auto-continue's choice is the chat's: read as the tray unfolds, shown
    /// as no chip, and still there once a message went.
    #[test]
    fn auto_continue_is_the_chats_own_setting() {
        let mut a = super::super::test_app("compose-auto");
        let r = row("s:1", "claude");
        let core = OverlayPaths::from_data(&a.data.to_string_lossy()).core;
        let file = json!({ "chats": { "id-S:1": { "auto": "never" } } });
        std::fs::create_dir_all(core.auto_state().parent().unwrap()).unwrap();
        std::fs::write(core.auto_state(), file.to_string()).unwrap();
        on(&mut a, r.clone());
        let auto = |a: &App| -> &'static str {
            let c = a.compose_view(&r).unwrap();
            let row = c.rows.iter().find(|r| r.id == "auto").unwrap();
            row.picks.iter().find(|p| p.on).unwrap().value
        };
        assert_eq!(auto(&a), "default", "not read yet");
        a.compose_click("compose:plus");
        assert_eq!(auto(&a), "never");
        assert!(a.compose_view(&r).unwrap().picked.is_empty());
        let went = |done: bool| Outcome {
            done,
            text: "said".into(),
            ..Outcome::refused(String::new())
        };
        a.compose_autoed("claude:id-s:1", "always", went(false), None);
        assert_eq!(auto(&a), "never", "refused");
        a.compose_autoed("claude:id-s:1", "always", went(true), None);
        assert_eq!(auto(&a), "always");
        a.compose_sent("claude:id-s:1", "", &[], went(true), None);
        assert_eq!(auto(&a), "always", "a Send does not take it back");
    }

    /// Each chat has its own words, put back as its card comes again.
    #[test]
    fn each_chat_keeps_its_own_words() {
        let mut a = super::super::test_app("compose-drafts");
        let text = |a: &App| a.scenes[CARD].get_ed_text().to_string();
        on(&mut a, row("s:1", "claude"));
        a.compose_place(&mark());
        a.compose_type("for one");
        on(&mut a, row("s:2", "claude"));
        a.compose_place(&mark());
        assert_eq!(text(&a), "");
        a.compose_type("for two");
        // the same chat under another row's key
        let mut r = row("s:1", "claude");
        r["key"] = json!("r:1");
        r["kind"] = json!("recent");
        on(&mut a, r);
        a.compose_place(&mark());
        assert_eq!(text(&a), "for one");
    }

    /// A send that queued empties the box and its picks, but not words typed
    /// since; one refused keeps all of it.
    #[test]
    fn a_send_empties_the_box_only_when_it_queued() {
        let mut a = super::super::test_app("compose-sent");
        let r = row("s:1", "claude");
        let chat = chat_of(&r).unwrap();
        on(&mut a, r.clone());
        a.compose_place(&mark());
        a.compose_type("go on");
        a.compose_click("compose:pick:model:opus");
        let o = |done: bool| Outcome {
            text: "words".into(),
            tone: if done { "dim" } else { "warn" },
            done,
            wake: None,
            job: Value::Null,
        };
        a.compose_sent(&chat, "go on", &[], o(false), None);
        let c = a.compose_view(&r).unwrap();
        assert_eq!((c.text.as_str(), &c.picked[..]), ("go on", &["Opus"][..]));
        assert_eq!(c.said, Some(("words".into(), true)));
        a.compose_type("and more");
        a.compose_sent(&chat, "go on", &[], o(true), None);
        assert_eq!(a.compose_view(&r).unwrap().text, "and more");
        a.compose_sent(&chat, "and more", &[], o(true), None);
        let c = a.compose_view(&r).unwrap();
        assert!(c.text.is_empty() && c.picked.is_empty());
        assert_eq!(a.scenes[CARD].get_ed_text().as_str(), "");
    }

    fn waits(id: &str, says: &str) -> Waiting {
        Waiting {
            id: id.into(),
            provider: "claude".into(),
            session: "ID-s:1".into(),
            says: says.into(),
            auto: false,
        }
    }

    /// A chat's line counts its own queue's messages, whatever the ids' case,
    /// and says when the first of them goes. The continue a cut-off chat's
    /// card shows as its answer is not one more.
    #[test]
    fn a_cards_line_counts_its_own_chats_queue() {
        let mut a = super::super::test_app("compose-own");
        let line = |a: &App, r: &Value| a.compose_view(r).unwrap().queued;
        let one = row("S:1", "Claude");
        assert_eq!(line(&a, &one), "");
        a.compose_waiting(vec![waits("j1", "sends 14:05")]);
        assert_eq!(line(&a, &one), "1 queued \u{B7} sends 14:05");
        assert_eq!(line(&a, &row("s:2", "claude")), "", "another chat's");
        a.compose_waiting(vec![
            waits("j1", "sends 14:05"),
            waits("j2", "after #1"),
            waits("j3", "after #2"),
        ]);
        assert_eq!(line(&a, &one), "3 queued \u{B7} next sends 14:05");
        let mut cut = row("s:1", "claude");
        cut["status"] = json!("cutoff");
        cut["auto"] = json!({ "state": "armed" });
        a.compose_waiting(vec![Waiting {
            auto: true,
            ..waits("j1", "sends 14:05")
        }]);
        assert_eq!(line(&a, &cut), "");
        assert_eq!(line(&a, &one), "1 queued \u{B7} sends 14:05", "not cut off");
    }

    /// The line says what a click does where the pointer rests, and the click
    /// asks the host for the queue at that chat.
    #[test]
    fn the_queued_line_opens_the_queue_at_its_chat() {
        let mut a = super::super::test_app("compose-queued");
        on(&mut a, row("s:1", "claude"));
        let tip = |a: &App| a.tip_want.as_ref().map(|(t, _)| t.clone());
        a.card_hit(QUEUED, "enter");
        assert_eq!(tip(&a).as_deref(), Some("Open in the queue"));
        a.card_hit(QUEUED, "leave");
        assert_eq!(tip(&a), None);
        a.card_hit(QUEUED, "enter");
        assert!(!a.data.join("overlay-cmd").exists(), "a rest asks nothing");
        a.compose_click(QUEUED);
        assert_eq!(tip(&a), None);
        let sent = std::fs::read_to_string(a.data.join("overlay-cmd")).unwrap();
        assert!(sent.trim_end().ends_with(" queue-show ID-s:1"), "{sent}");
        // where marks say the line, its words are over what the click does
        a.compose_waiting(vec![waits("j1", "sends 14:05")]);
        a.card_hit(QUEUED, "enter");
        assert_eq!(
            tip(&a).as_deref(),
            Some("1 queued \u{B7} sends 14:05\nOpen in the queue")
        );
        a.card_hit(QUEUED, "leave");
        assert_eq!(tip(&a), None);
    }

    /// The console's pick brings its chat's card up once the panel shows, on
    /// the panel's own row where it has one, and holds it till the box can
    /// take the keys.
    #[test]
    fn the_consoles_pick_brings_its_card() {
        let mut a = super::super::test_app("compose-write");
        let paths = OverlayPaths::from_data(&a.data.to_string_lossy());
        let mut old = row("recent:1", "claude");
        old["kind"] = json!("recent");
        std::fs::create_dir_all(paths.console_write().parent().unwrap()).unwrap();
        std::fs::write(paths.console_write(), old.to_string()).unwrap();
        a.write_asked();
        assert!(!a.write_owed(), "the panel is not shown yet");
        a.shown = true;
        a.write_tick();
        assert!(a.write_owed() && a.compose_holds());
        assert_eq!(a.chip.key(), "recent:1");
        a.write_keys();
        assert!(a.write_owed(), "its card is not drawn yet");
        a.card_up = true;
        a.compose_place(&mark());
        a.write_keys();
        assert!(!a.write_owed());
        // the panel's row of the same chat, not the console's
        let mut r = row("s:9", "claude");
        r["sessionId"] = old["sessionId"].clone();
        a.snap = Rc::new(json!({ "rows": [r] }));
        a.write_asked();
        assert_eq!(a.chip.key(), "s:9");
        // folded, it unfolds for the row, in either view
        for view in [None, Some(0)] {
            a.typing.owed = None;
            a.st.disguise = view;
            a.st.collapsed = true;
            a.write_asked();
            assert!(!a.st.collapsed && a.write_owed(), "{view:?}");
        }
        std::fs::write(paths.console_write(), "{}").unwrap();
        a.typing.owed = None;
        a.write_asked();
        assert!(!a.write_owed(), "no chat, no card");
    }

    /// An empty box sends nothing.
    #[test]
    fn enter_in_an_empty_box_sends_nothing() {
        let mut a = super::super::test_app("compose-empty");
        let r = row("s:1", "claude");
        on(&mut a, r.clone());
        a.compose_place(&mark());
        a.compose_type("  \n");
        assert!(a.compose_key("send"), "the key is taken all the same");
        assert!(!a.compose_view(&r).unwrap().sending);
    }

    /// The files are copied each to its own folder, so two of a name both go.
    #[test]
    fn files_of_one_name_are_both_copied() {
        let a = super::super::test_app("compose-files");
        let (x, y) = (a.data.join("x"), a.data.join("y"));
        for (d, t) in [(&x, "1"), (&y, "2")] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("a.txt"), t).unwrap();
        }
        let root = a.compose_root();
        let got = copied(&root, &[x.join("a.txt"), y.join("a.txt")]).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(std::fs::read_to_string(&got[1]).unwrap(), "2");
        assert!(x.join("a.txt").exists(), "the user's own stays");
        drop_copies(&got);
        assert!(!got[0].exists());
        assert!(copied(&root, &[x.join("none")]).is_err());
    }
}
