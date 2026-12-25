// The new chat's form (K30 to K38, K52, K58), which stands in the details'
// place while it is open: its folder and name, the prompt and its draft, the
// When, Mode and Model drop-downs and their hint, the sentence that says what
// Send will do, and the folder dialog. A chat there already is written to on
// its card on the panel, never here. The WPF console's `Select-ChatConsoleNew`
// and `Update-ChatConsoleOptions` are what it mirrors; the words each decides
// are the model's ([when], [preview], [block]), ported and held to vectors, so
// this file only gathers what they are given from the window and from what the
// shell holds, and shows what they say.
//
// The draft (`Save-ChatConsoleDraft`) is console-state.json's
// `draft`, put into the state when [Shell::save_state] writes it: a second
// after the last change (the timer in `start`), and on every way out. It is
// the WPF console's own shape, so either console opens the other's.
//
// The folder dialog (K52, 4.6) is the one thing here that waits on the user
// for as long as they like. Its answer comes back through
// `slint::invoke_from_event_loop` as a worker's do; while it is up the window
// takes no input (the `modal` property, and the OS: the dialog's owner is
// disabled), the word back says `underWay`, and `back` and `key` lines are
// held and run, in order, once it has closed. Tests never open a real one:
// `dialog <path>|hold|cancel|real` (drive.rs) is the seam, and a console that
// has a drive file and no seam says so instead of showing one.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::Local;
use serde_json::Value;
use slint::{Model, ModelRc, SharedString, VecModel};

use super::chats::restart_row;
use super::model::block::limit_block;
use super::model::preview::{self, Queue, send_preview};
use super::model::when::convert_from_when;
use super::state::{self, Draft, DraftTarget};
use super::view::{DdRow, FolderChip, Opt};
use super::{Answered, worker};
use super::{Shell, sys, with_shell};
use crate::hud::folder_key;
use crate::model::{eq, get, s};
use crate::{clock, kit, selflog, ui};

/// `$script:ChatConsoleModes`, `$script:ChatConsoleModels` and
/// `$script:ChatqCodexSandboxes`: the words each chip row offers after its
/// "the chat's own".
pub const MODES: [&str; 5] = [
    "default",
    "acceptEdits",
    "auto",
    "plan",
    "bypassPermissions",
];
pub const MODELS: [&str; 3] = ["opus", "sonnet", "haiku"];
pub const SANDBOXES: [&str; 3] = ["read-only", "workspace-write", "danger-full-access"];

/// How long a change waits before the draft is written: the WPF console's
/// pass saved it once it was this old.
const DRAFT_WAIT: Duration = Duration::from_secs(1);

/// The When chips' tooltips (`Update-ChatConsoleOptions`'s
/// `$whenTips`, less At's: D27). The field's is a fixed one: the only box
/// there is is In's.
const WHEN_TIPS: [&str; 3] = [
    "At the front of the queue: it goes next - within seconds, or once the job running now ends",
    "Behind what is queued - the continues, then the prompts waiting",
    "Not before so long from now: 90m, 2h, 1d",
];

/// The choices of the When row: value and label ([WHEN_TIPS] has each one's
/// tip).
pub(super) const WHEN: [(&str, &str); 3] = [
    ("next", "Next in line"),
    ("turn", "In turn"),
    ("in", "After a delay"),
];

/// What the folder dialog answers in a test: `dialog <path>` (that folder),
/// `dialog cancel` (Cancel) or `dialog hold` (it stays up); each stays until
/// another is given, `dialog real` takes it away.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Seam {
    Path(String),
    Cancel,
    Hold,
}

/// The folder dialog while it is up: `held` for the seam's, which no
/// thread of the process shows.
pub(super) struct Dialog {
    pub held: bool,
}

/// A line that came while the dialog was up (4.6), run once it has closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Waiting {
    Back,
}

/// What the compose pane keeps between clicks.
pub(super) struct ComposeState {
    /// the choices: When (next, turn, in), and the mode and the model, ""
    /// for the default
    pub when: String,
    pub mode: String,
    pub model: String,
    /// the draft changed at this time, and has not been written
    pub dirty: Option<Instant>,
    /// the drafts written, for a test to count
    pub saves: u32,
    pub dialog: Option<Dialog>,
    pub seam: Option<Seam>,
    pub waiting: Vec<Waiting>,
    when_opts: Dd,
    mode_opts: Dd,
    model_opts: Dd,
    recent: Rc<VecModel<FolderChip>>,
    /// what the pane says now, for `text` to read back
    hint: &'static str,
    preview: String,
    warn: bool,
}

impl ComposeState {
    pub fn new() -> ComposeState {
        ComposeState {
            when: "next".into(),
            mode: String::new(),
            model: String::new(),
            dirty: None,
            saves: 0,
            dialog: None,
            seam: None,
            waiting: Vec::new(),
            when_opts: Dd::new(),
            mode_opts: Dd::new(),
            model_opts: Dd::new(),
            recent: Rc::new(VecModel::default()),
            hint: "",
            preview: String::new(),
            warn: false,
        }
    }
}

/// What a dropdown of the window holds (view.rs `Pick`): the rows of its
/// list, and the value each one presses (`when:<v>`, `mode:<v>`, or the id of
/// a run-as choice in the details). The models live as long as the window, so
/// a row that is the same is not written again and a list that is open stays.
pub(super) struct Dd {
    pub rows: Rc<VecModel<DdRow>>,
    pub vals: Rc<VecModel<SharedString>>,
}

impl Dd {
    pub fn new() -> Dd {
        Dd {
            rows: Rc::new(VecModel::default()),
            vals: Rc::new(VecModel::default()),
        }
    }

    /// The list `opts` says, the one `on` marked; what the closed box says is
    /// returned: the choice in force ("" where none is).
    pub fn set(&self, opts: Vec<Opt>) -> SharedString {
        let said = opts
            .iter()
            .find(|o| o.on)
            .map_or_else(SharedString::new, |o| o.label.clone());
        fill(&self.vals, opts.iter().map(|o| o.value.clone()).collect());
        fill(
            &self.rows,
            opts.into_iter()
                .map(|o| DdRow {
                    text: o.label,
                    tip: o.tip,
                    on: o.on,
                    enabled: true,
                })
                .collect(),
        );
        said
    }

    /// The words of the rows, in order.
    pub fn labels(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.text.to_string()).collect()
    }
}

/// A row of chips from (value, label, tip), the one holding `now` on.
fn opts(items: &[(&str, &str, &str)], now: &str) -> Vec<Opt> {
    items
        .iter()
        .map(|(value, label, tip)| Opt {
            label: (*label).into(),
            value: (*value).into(),
            tip: (*tip).into(),
            on: *value == now,
        })
        .collect()
}

/// What the mode means for a run with nobody there to answer
/// (`Update-ChatConsoleOptions`'s `switch ($m)`: PowerShell's
/// `switch` and `-in` ignore case).
pub fn mode_hint(mode: &str) -> Option<&'static str> {
    mode_hint_with(mode, false)
}

/// [mode_hint] where `permit_on` is config.json's `permit.on`: the run's
/// bridge then sends a request that would ask to the phone, not a denial.
/// `permit.on` alone: there is no job until it is queued, so no readiness
/// check, hence "if ready"; the queue message gives the reason.
pub fn mode_hint_with(mode: &str, permit_on: bool) -> Option<&'static str> {
    match mode.to_lowercase().as_str() {
        "plan" => Some("plan mode stops at a plan - auto lets it act"),
        "bypasspermissions" => Some("bypassPermissions runs everything without asking"),
        "default" | "manual" if permit_on => Some(
            "anything that would ask goes to your phone if ready (permissions from the phone on) - acceptEdits or auto lets it edit",
        ),
        "default" | "manual" => {
            Some("anything that would ask is denied unattended - acceptEdits or auto lets it edit")
        }
        _ => None,
    }
}

/// config.json's `permit.on` ([Get-ChatqPermitConfig](src/permit.ps1): on
/// only where it is true). The snapshot's config does not carry it, so it
/// is read from the data folder as the hint is drawn.
pub(crate) fn permit_on(data: &std::path::Path) -> bool {
    let cfg = chatq_core::config::read_config(
        &data.join("config.json"),
        chatq_core::time::Flavour::Desktop,
    );
    get(&cfg, "permit")
        .and_then(|p| get(p, "on"))
        .is_some_and(|v| *v == Value::Bool(true))
}

/// What a sandbox picked for a Codex chat means, "" for none picked.
/// `codex exec resume` writes the run's sandbox into the chat's record, so a
/// pick stays for every job after it that picks none.
pub fn sandbox_hint(sandbox: &str) -> &'static str {
    match sandbox {
        "" => "",
        "read-only" => "read-only can read, not edit - and it sticks: later messages run in it too",
        "danger-full-access" => {
            "full access runs everything with no sandbox, and nobody is there to stop it - and it sticks: later messages run in it too"
        }
        _ => "it sticks: later messages to this chat run in it too",
    }
}

/// `Split-Path $f.TrimEnd('\', '/') -Leaf`: the last part of a folder's path.
pub(super) fn leaf(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    t.rsplit(['\\', '/'])
        .next()
        .filter(|l| !l.is_empty())
        .unwrap_or(t)
        .to_string()
}

/// `@(@($j.cwd) + @($C.State.folders | Where-Object { $_ -and $_ -ne $j.cwd }) |
/// Select-Object -First 10)`: the folder a send used first, the others after
/// it, a repeat of it dropped (`-ne` is case-blind), ten at most.
fn folders_after(cwd: &str, old: Vec<String>) -> Vec<String> {
    let mut folders = vec![cwd.to_string()];
    folders.extend(old.into_iter().filter(|f| !f.eq_ignore_ascii_case(cwd)));
    folders.truncate(10);
    folders
}

/// One row of a model written only where it changed, so a redraw each second
/// does not rebuild the chips under the pointer.
pub(super) fn fill<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (i, r) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&r) {
            model.set_row_data(i, r);
        }
    }
}

impl Shell {
    /// Wired once, with the rest.
    pub(super) fn wire_compose(&self) {
        {
            let c = self.compose.borrow();
            self.ui
                .set_when_rows(ModelRc::from(c.when_opts.rows.clone()));
            self.ui
                .set_when_vals(ModelRc::from(c.when_opts.vals.clone()));
            self.ui
                .set_mode_rows(ModelRc::from(c.mode_opts.rows.clone()));
            self.ui
                .set_mode_vals(ModelRc::from(c.mode_opts.vals.clone()));
            self.ui
                .set_model_rows(ModelRc::from(c.model_opts.rows.clone()));
            self.ui
                .set_model_vals(ModelRc::from(c.model_opts.vals.clone()));
            self.ui.set_recent_folders(ModelRc::from(c.recent.clone()));
        }
        self.ui
            .on_prompt_edited(|| with_shell(|s| s.draft_changed()));
        self.ui.on_name_edited(|| with_shell(|s| s.draft_changed()));
        // the job box's words are kept beside the draft
        self.ui.on_edit_edited(|| with_shell(|s| s.draft_changed()));
        self.ui
            .on_folder_edited(|| with_shell(|s| s.folder_edited()));
        self.ui.on_when_edited(|| with_shell(|s| s.when_edited()));
        self.ui
            .on_same_folder(|a, b| folder_key(&a) == folder_key(&b));
    }

    /// The draft `Restore-ChatConsoleDraft` reads out of the
    /// state: the words, the choices, and the form open where it was. One an
    /// older console kept for a chat opens nothing; + brings its words back.
    pub(super) fn compose_restore(&self) {
        let draft = state::draft_of(&self.state.borrow());
        // the staging is looked after with a draft or without one: the folders
        // no draft names are swept either way
        self.stage_restore(draft.as_ref().map_or(&Value::Null, |d| &d.files));
        let Some(d) = draft else {
            return;
        };
        {
            let mut c = self.compose.borrow_mut();
            c.when = d.when.clone();
            c.mode = d.mode.clone();
            c.model = d.model.clone();
        }
        self.ui.set_prompt(d.text.as_str().into());
        self.ui.set_folder(d.new_cwd.as_str().into());
        self.ui.set_chat_name(d.new_name.as_str().into());
        self.ui.set_when(d.when_value.as_str().into());
        self.ui
            .set_is_new(d.target.is_some_and(|t| t.kind == "new"));
        self.compose_now();
    }

    /// What the draft is now, as `Save-ChatConsoleDraft` takes it.
    fn draft_now(&self) -> Draft {
        let cwd = self.ui.get_folder().to_string();
        let target = self.ui.get_is_new().then(|| DraftTarget {
            kind: "new".into(),
            id: None,
            provider: Some("claude".into()),
            title: None,
            project: None,
            cwd: Some(cwd.clone()),
            path: None,
        });
        let c = self.compose.borrow();
        Draft {
            target,
            text: self.ui.get_prompt().to_string(),
            files: self.draft_files(),
            when: c.when.clone(),
            when_value: self.ui.get_when().to_string(),
            mode: c.mode.clone(),
            model: c.model.clone(),
            sandbox: String::new(),
            new_cwd: cwd,
            new_name: self.ui.get_chat_name().to_string(),
        }
    }

    /// The state with the draft put in it, for [Shell::save_state] to write.
    pub(super) fn put_draft(&self, st: &mut Value) {
        state::put(st, "draft", state::draft_value(&self.draft_now()));
        let mut c = self.compose.borrow_mut();
        c.dirty = None;
        c.saves += 1;
    }

    /// Something the draft holds changed: it is written once it is a second
    /// old (Dirty of the WPF console).
    pub(super) fn draft_changed(&self) {
        self.compose.borrow_mut().dirty = Some(Instant::now());
    }

    /// The timer: a change a second old is written.
    pub(super) fn draft_tick(&self) {
        let due = self
            .compose
            .borrow()
            .dirty
            .is_some_and(|t| t.elapsed() >= DRAFT_WAIT);
        if due {
            self.save_state();
        }
    }

    /// The folder box changed: a new chat starts where it says.
    pub(super) fn folder_edited(&self) {
        self.draft_changed();
        self.compose_now();
    }

    /// The When field changed: the sentence under the prompt follows it.
    pub(super) fn when_edited(&self) {
        self.draft_changed();
        self.compose_now();
    }

    /// The form's own buttons and choices, by the id `press` gave: None for an
    /// id that is not its.
    pub(super) fn compose_act(&self, what: &str, key: &str) -> Option<Answered> {
        Some(match what {
            "newin" => self.new_chat(key),
            "browse" => self.browse(),
            "folderchip" => self.folder_chip(key),
            "when" => self.when_pick(key),
            "when-step" => self.when_step(key),
            "mode" | "model" => self.option_pick(what, key),
            "send" => self.send_button(),
            _ => return None,
        })
    }

    /// New chat under the + of a project's heading: the form for a new Claude chat (K58: no
    /// Codex) in `cwd`, the prompt with the keys; "" (the + where nothing is
    /// queued) is the folder box's folder, else the last one used. Pressed
    /// again for the same folder it closes, what is in it kept.
    fn new_chat(&self, cwd: &str) -> Answered {
        let boxed = self.ui.get_folder().to_string();
        if self.ui.get_is_new() && (cwd.is_empty() || folder_key(&boxed) == folder_key(cwd)) {
            self.form_close();
            return Answered::Shown;
        }
        let to = if !cwd.is_empty() {
            cwd.to_string()
        } else if !boxed.is_empty() {
            boxed
        } else {
            self.recent_folders().into_iter().next().unwrap_or_default()
        };
        self.ui.set_folder(to.as_str().into());
        self.form_open();
        self.ui.invoke_focus_at(if to.is_empty() { 1 } else { 0 });
        selflog::line("console: + of a project, the form is open");
        Answered::Shown
    }

    /// The new chat's form shown.
    pub(super) fn form_open(&self) {
        self.ui.set_is_new(true);
        self.draft_changed();
        self.compose_now();
    }

    /// The form gone, its words kept for the next +.
    pub(super) fn form_close(&self) {
        if self.ui.get_is_new() {
            // a box that is not shown would go on taking what is typed
            if self.ui.get_form_focused() {
                self.ui.invoke_focus_keys();
            }
            self.ui.set_is_new(false);
            self.draft_changed();
            self.compose_now();
        }
    }

    /// The folders the state keeps, newest first.
    pub(super) fn recent_folders(&self) -> Vec<String> {
        let st = self.state.borrow();
        st.as_object()
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case("folders")))
            .and_then(|(_, v)| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|f| !f.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A recent folder's chip: its folder into the box.
    fn folder_chip(&self, n: &str) -> Answered {
        let Some(f) = n
            .parse::<usize>()
            .ok()
            .and_then(|n| self.recent_folders().get(n).cloned())
        else {
            return self.answer(&format!("no recent folder {n}"), "warn");
        };
        self.ui.set_folder(f.as_str().into());
        self.folder_edited();
        Answered::Shown
    }

    /// A When chip; In asks for its field.
    fn when_pick(&self, v: &str) -> Answered {
        // At is gone (D27): a drive line that still says it means In
        let v = if v.eq_ignore_ascii_case("at") {
            "in"
        } else {
            v
        };
        if !WHEN.iter().any(|(w, _)| *w == v) {
            return self.answer(&format!("no When choice {v}"), "warn");
        }
        self.compose.borrow_mut().when = v.to_string();
        self.draft_changed();
        self.compose_now();
        if v == "in" {
            self.ui.invoke_focus_at(2);
        }
        Answered::Shown
    }

    /// Left or Right on the When stop: the next choice either way, none past
    /// the ends.
    fn when_step(&self, delta: &str) -> Answered {
        let at = WHEN
            .iter()
            .position(|(w, _)| *w == self.compose.borrow().when)
            .unwrap_or(0) as i32;
        let to = at + delta.parse::<i32>().unwrap_or(0).signum();
        match usize::try_from(to).ok().and_then(|i| WHEN.get(i)) {
            Some((w, _)) => self.when_pick(w),
            None => Answered::Quiet("no When choice past the ends"),
        }
    }

    /// A mode or a model: "" is the default.
    fn option_pick(&self, what: &str, v: &str) -> Answered {
        let known: &[&str] = if what == "mode" { &MODES } else { &MODELS };
        if !v.is_empty() && !known.contains(&v) {
            return self.answer(&format!("no {what} {v}"), "warn");
        }
        {
            let mut c = self.compose.borrow_mut();
            if what == "mode" {
                c.mode = v.to_string();
            } else {
                c.model = v.to_string();
            }
        }
        self.draft_changed();
        self.compose_now();
        Answered::Shown
    }

    /// The folder a new chat was queued in, first of the ten kept
    /// (`Invoke-ChatConsoleSend`: `State.folders`), the
    /// others as they were, a repeat of it dropped (PowerShell's `-ne` is
    /// case-blind). The state is written with the next save.
    pub(super) fn keep_folder(&self, cwd: &str) {
        if cwd.is_empty() {
            return;
        }
        let folders = folders_after(cwd, self.recent_folders());
        state::put(
            &mut self.state.borrow_mut(),
            "folders",
            serde_json::json!(folders),
        );
    }

    // ---- K52: the folder dialog -----------------------------------------

    pub(super) fn dialog_up(&self) -> bool {
        self.compose.borrow().dialog.is_some()
    }

    /// Browse (`Invoke-ChatConsoleBrowse`): the folder
    /// dialog, over the console, for a new chat's folder.
    fn browse(&self) -> Answered {
        if self.dialog_up() {
            return self.answer("the folder dialog is up already", "dim");
        }
        if !self.ui.get_is_new() {
            return Answered::Quiet("Browse is the new chat's form's, which is shut");
        }
        let seam = self.compose.borrow().seam.clone();
        match seam {
            Some(Seam::Path(p)) => {
                selflog::line(&format!("console: the folder dialog's seam says {p}"));
                self.dialog_done(Ok(Some(PathBuf::from(p))));
                Answered::Shown
            }
            Some(Seam::Cancel) => {
                selflog::line("console: the folder dialog's seam says cancel");
                self.dialog_done(Ok(None));
                Answered::Shown
            }
            Some(Seam::Hold) => {
                selflog::line("console: the folder dialog is up (held by the seam)");
                self.dialog_open(true);
                Answered::Shown
            }
            None if self.drive.is_some() => {
                selflog::line("console: browse: no dialog seam under a drive file");
                self.answer(
                    "browse: a drive file has no dialog - dialog <path> first",
                    "warn",
                )
            }
            None => {
                self.dialog_open(false);
                let owner = self.hwnd.get().map(|h| h.0 as isize);
                let start = self.ui.get_folder().to_string();
                worker::then(
                    "console-dialog",
                    move || {
                        // `Invoke-ChatConsoleBrowse`'s dialog (K52)
                        kit::sys::pick_folder(owner, "The folder the new chat works in", &start)
                    },
                    |s, r| s.dialog_done(r.unwrap_or_else(|f| Err(f.why().into()))),
                );
                Answered::Begun
            }
        }
    }

    /// The dialog is up: the window takes no input, and the word back says
    /// something is under way.
    fn dialog_open(&self, held: bool) {
        self.compose.borrow_mut().dialog = Some(Dialog { held });
        self.ui.set_modal(true);
        self.under_way_now();
    }

    /// The dialog's answer: the folder picked into the box, or none for Cancel.
    /// The lines that came while it was up run now, in order.
    pub(super) fn dialog_done(&self, answer: Result<Option<PathBuf>, String>) {
        self.compose.borrow_mut().dialog = None;
        self.ui.set_modal(false);
        self.under_way_now();
        match answer {
            Ok(Some(p)) => {
                selflog::line(&format!(
                    "console: the folder dialog picked {}",
                    p.display()
                ));
                self.ui.set_folder(p.to_string_lossy().as_ref().into());
                self.folder_edited();
            }
            Ok(None) => selflog::line("console: the folder dialog was cancelled"),
            Err(e) => {
                selflog::line(&format!("console: the folder dialog failed: {e}"));
                self.say(&format!("the folder dialog failed: {e}"), "warn");
            }
        }
        self.run_waiting();
    }

    /// The lines that came while the dialog was up, a Send step ran or a
    /// native write was on its thread, run in order once none is.
    pub(super) fn run_waiting(&self) {
        if self.dialog_up() || self.send.borrow().holds_back() {
            return;
        }
        let waiting = std::mem::take(&mut self.compose.borrow_mut().waiting);
        for w in waiting {
            if self.why.get().is_some() {
                break;
            }
            selflog::line(&format!(
                "console: running a line held for the dialog: {w:?}"
            ));
            match w {
                Waiting::Back => self.end("back"),
            }
        }
    }

    /// `dialog <path>|hold|cancel|real` (drive.rs): while a held dialog is up
    /// it is answered; else the seam's word for the next Browse.
    pub(super) fn dialog_drive(&self, word: &str) {
        let held = self
            .compose
            .borrow()
            .dialog
            .as_ref()
            .is_some_and(|d| d.held);
        if held {
            match word {
                "cancel" => self.dialog_done(Ok(None)),
                // another hold is the same dialog still up
                "hold" => {}
                p => self.dialog_done(Ok(Some(PathBuf::from(p)))),
            }
            return;
        }
        self.compose.borrow_mut().seam = match word {
            "real" => None,
            "hold" => Some(Seam::Hold),
            "cancel" => Some(Seam::Cancel),
            p => Some(Seam::Path(p.to_string())),
        };
    }

    /// Back (a `back` line, or Alt+F4 with nobody to ask): at once, or
    /// once the dialog is closed (4.6). A Send step that runs holds it too:
    /// WPF's Send ends inside the click, and a console gone before the step's
    /// answer would leave the prompt in the draft of a job already made. So
    /// does a job button's native write, which the end would cut off on its
    /// thread.
    pub(super) fn back_request(&self) {
        if self.dialog_up() {
            selflog::line("console: back held for the folder dialog");
            self.compose.borrow_mut().waiting.push(Waiting::Back);
            self.say("back waits for the folder dialog", "dim");
            return;
        }
        let (holds, sending) = {
            let st = self.send.borrow();
            (st.holds_back(), st.sending())
        };
        if holds {
            let what = if sending { "send" } else { "write" };
            selflog::line(&format!("console: back held for the {what}"));
            self.compose.borrow_mut().waiting.push(Waiting::Back);
            self.say(&format!("back waits for the {what}"), "dim");
            return;
        }
        self.end("back");
    }

    /// A `show` or `quiet` came after a `back` still held: the panel wants
    /// the column again.
    pub(super) fn back_withdrawn(&self) {
        let withdrawn = {
            let mut c = self.compose.borrow_mut();
            let had = c.waiting.len();
            c.waiting.retain(|w| *w != Waiting::Back);
            c.waiting.len() < had
        };
        if withdrawn {
            selflog::line("console: the held back is withdrawn");
            if self.ui.get_status().starts_with("back waits") {
                self.set_status("", "dim");
            }
        }
    }

    /// The console ends with a dialog up (eof, the host gone): it is cancelled
    /// (4.6), the draft saved after it as for any other end.
    pub(super) fn dialog_cancel_for_end(&self) {
        let up = self.compose.borrow_mut().dialog.take().is_some();
        if up {
            selflog::line("console: the folder dialog cancelled, the console ends");
            self.ui.set_modal(false);
            sys::close_dialogs();
        }
    }

    // ---- what the pane shows --------------------------------------------

    /// The form drawn from what is held: the choices, the hint, and the
    /// sentence that says what Send will do (`Update-ChatConsolePreview`).
    pub(super) fn compose_now(&self) {
        let is_new = self.ui.get_is_new();
        let (when, mode, model) = {
            let c = self.compose.borrow();
            (c.when.clone(), c.mode.clone(), c.model.clone())
        };
        let when_rows: Vec<(&str, &str, &str)> = WHEN
            .iter()
            .zip(WHEN_TIPS)
            .map(|((v, l), tip)| (*v, *l, tip))
            .collect();
        // the mode called default is what a new chat has with none picked:
        // one row for the two
        fn with_default(words: &[&'static str]) -> Vec<(&'static str, &'static str, &'static str)> {
            let named = words.iter().filter(|w| **w != "default");
            std::iter::once(("", "default", ""))
                .chain(named.map(|w| (*w, *w, "")))
                .collect()
        }
        let mode_on = if mode == "default" { "" } else { &mode };
        // what the mode means for a run with nobody there to answer
        let m = if mode.is_empty() { "default" } else { &mode };
        let hint = mode_hint_with(m, permit_on(&self.data)).unwrap_or("");
        let (preview, warn) = self.preview_now(&when);
        let mut c = self.compose.borrow_mut();
        self.ui
            .set_when_sum(c.when_opts.set(opts(&when_rows, &when)));
        self.ui
            .set_mode_sum(c.mode_opts.set(opts(&with_default(&MODES), mode_on)));
        self.ui
            .set_model_sum(c.model_opts.set(opts(&with_default(&MODELS), &model)));
        let recent = self
            .recent_folders()
            .into_iter()
            .take(if is_new { 6 } else { 0 })
            .map(|p| FolderChip {
                label: leaf(&p).into(),
                path: p.into(),
            })
            .collect();
        fill(&c.recent, recent);
        self.ui.set_when_choice(when.as_str().into());
        self.ui.set_hint(hint.into());
        self.ui.set_preview(preview.as_str().into());
        self.ui.set_preview_warn(warn);
        self.ui
            .set_send_label(if when == "next" { "Send" } else { "Queue" }.into());
        c.hint = hint;
        c.preview = preview;
        c.warn = warn;
    }

    /// What Send will do, and whether it is a warning
    /// (`Update-ChatConsolePreview`).
    fn preview_now(&self, when: &str) -> (String, bool) {
        let plan = convert_from_when(when, &self.ui.get_when(), Local::now().naive_local());
        let provider = "claude";
        let (ahead, running, blocks, slots) = self.queue_view(provider);
        let feed = self.feed.borrow();
        let raw = feed.raw();
        let header = raw.and_then(|r| get(r, "header"));
        let rows: &[Value] = raw
            .and_then(|r| get(r, "rows"))
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice);
        // the chats the limit cut off, as the host's pass reads them
        // (PsInputs::from_snapshot): their Why, and when they come back
        let cut: Vec<Value> = rows
            .iter()
            .filter(|r| eq(&s(r, "status"), "cutoff"))
            .map(|r| {
                let why = match get(r, "auto").filter(|a| a.is_object()) {
                    Some(a) => s(a, "cutWhy"),
                    None if restart_row(r) => "restart".to_string(),
                    None => s(r, "stop"),
                };
                serde_json::json!({ "why": why, "resetsAt": get(r, "resetsAt") })
            })
            .collect();
        let null = Value::Null;
        let block = limit_block(
            &blocks,
            header.and_then(|h| get(h, "usage")).unwrap_or(&null),
            &Value::Array(cut),
            provider,
            ui::epoch_ms(),
            &clock::local_wall,
        );
        let watcher = header.is_some_and(|h| eq(&s(h, "watcher"), "running"));
        let target = preview::Target {
            kind: "new".into(),
            live: None,
            provider: Some(provider.into()),
        };
        let text = send_preview(
            Some(&target),
            &plan,
            block.as_ref(),
            Queue {
                ahead,
                watcher,
                running,
                slots,
                now: Local::now().naive_local(),
            },
        );
        (text, plan.error.is_some())
    }

    /// What `text <id>` says of the form: `compose` (`none` while it is
    /// closed, else new, claude, When, mode, model, tab-separated), `name`,
    /// `chips` (a line a row: its label, the value in force, the labels),
    /// `hints`, `preview`,
    /// `preview-tone`, `send-label`, `folders` (the recent chips' folders),
    /// `draft` (what would be saved now), `draft-saves` and `dialog`
    /// (`none`, or `up held|real` and the lines waiting for it).
    pub(super) fn compose_text(&self, id: &str) -> Option<String> {
        let c = self.compose.borrow();
        Some(match id {
            "compose" => {
                if self.ui.get_is_new() {
                    format!("new\tclaude\t{}\t{}\t{}", c.when, c.mode, c.model)
                } else {
                    "none".to_string()
                }
            }
            "name" => self.ui.get_chat_name().to_string(),
            "chips" => {
                let row = |label: &str, now: &str, m: &Dd| {
                    format!("{label}\t{now}\t{}", m.labels().join("|"))
                };
                [
                    row("When", &c.when, &c.when_opts),
                    row("Mode", &c.mode, &c.mode_opts),
                    row("Model", &c.model, &c.model_opts),
                ]
                .join("\n")
            }
            "hints" => c.hint.to_string(),
            "preview" => c.preview.clone(),
            "preview-tone" => if c.warn { "warn" } else { "dim" }.to_string(),
            "send-label" => self.ui.get_send_label().to_string(),
            "folders" => c
                .recent
                .iter()
                .map(|f| f.path.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
            "draft" => {
                drop(c);
                state::draft_value(&self.draft_now()).to_string()
            }
            "draft-saves" => c.saves.to_string(),
            "dialog" => match &c.dialog {
                None => "none".to_string(),
                Some(d) => format!(
                    "up {} {}",
                    if d.held { "held" } else { "real" },
                    c.waiting.len()
                ),
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_sent_to_goes_first_without_a_repeat_and_ten_are_kept() {
        let old: Vec<String> = (0..12).map(|i| format!("C:\\f{i}")).collect();
        let kept = folders_after("c:\\F3", old.clone());
        assert_eq!(kept.len(), 10);
        assert_eq!(kept[0], "c:\\F3");
        assert_eq!(kept[1], "C:\\f0");
        assert!(!kept[1..].iter().any(|f| f.eq_ignore_ascii_case("c:\\f3")));
        assert_eq!(folders_after("C:\\new", Vec::new()), ["C:\\new"]);
    }

    #[test]
    fn a_chips_one_in_force_is_the_only_one_on() {
        let rows = opts(&[("", "as it ran", ""), ("plan", "plan", "")], "plan");
        assert_eq!(rows.iter().map(|o| o.on).collect::<Vec<_>>(), [false, true]);
        let rows = opts(&[("", "as it ran", ""), ("plan", "plan", "")], "");
        assert_eq!(rows.iter().map(|o| o.on).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn the_mode_says_what_it_means_for_a_run_nobody_answers() {
        assert!(mode_hint("plan").unwrap().starts_with("plan mode stops"));
        assert!(
            mode_hint("bypassPermissions")
                .unwrap()
                .contains("without asking")
        );
        // PowerShell's switch and -in ignore case
        assert_eq!(mode_hint("DEFAULT"), mode_hint("manual"));
        assert!(mode_hint("default").unwrap().contains("denied unattended"));
        assert_eq!(mode_hint("acceptEdits"), None);
        assert_eq!(mode_hint(""), None);
    }

    #[test]
    fn with_permits_on_a_request_that_would_ask_goes_to_the_phone() {
        let on = mode_hint_with("default", true).unwrap();
        assert!(on.contains("goes to your phone"), "{on}");
        assert!(!on.contains("denied"), "{on}");
        assert_eq!(mode_hint_with("manual", true), Some(on));
        assert_eq!(mode_hint_with("default", false), mode_hint("default"));
        // the other modes say the same either way
        assert_eq!(mode_hint_with("plan", true), mode_hint("plan"));
        assert_eq!(mode_hint_with("acceptEdits", true), None);
    }

    #[test]
    fn permit_on_is_read_from_config_json_and_only_true_counts() {
        // under the repo's data/, not the system temp
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../data/permit-on-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!permit_on(&d), "no config.json");
        for (json, want) in [
            (r#"{"permit":{"on":true}}"#, true),
            (r#"{"Permit":{"On":true}}"#, true),
            (r#"{"permit":{"on":false}}"#, false),
            (r#"{"permit":{}}"#, false),
            (r#"{"permit":null}"#, false),
        ] {
            std::fs::write(d.join("config.json"), json).unwrap();
            assert_eq!(permit_on(&d), want, "{json}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sandbox_picked_for_a_codex_chat_says_it_sticks() {
        assert_eq!(sandbox_hint(""), "");
        for sb in SANDBOXES {
            assert!(
                sandbox_hint(sb).contains("it sticks: later messages"),
                "{sb}"
            );
        }
        assert!(sandbox_hint("read-only").starts_with("read-only can read, not edit"));
        assert!(sandbox_hint("danger-full-access").contains("no sandbox"));
    }

    #[test]
    fn a_recent_folder_is_named_by_its_last_part() {
        assert_eq!(leaf(r"C:\work\app"), "app");
        assert_eq!(leaf(r"C:\work\app\"), "app");
        assert_eq!(leaf("/home/me/app/"), "app");
        assert_eq!(leaf(r"C:\"), "C:");
    }

    #[test]
    fn a_model_is_written_only_where_a_row_changed() {
        let m = VecModel::from(vec![1, 2, 3]);
        fill(&m, vec![1, 5, 3]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [1, 5, 3]);
        fill(&m, vec![9]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [9]);
    }
}
