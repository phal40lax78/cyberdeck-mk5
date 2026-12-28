// What the window's pages show and do, pure (docs/maintenance-spec.md 3.4.2):
// each page's model is made from the lines the operations of 4.3 said, and
// each click, tick or field answers with the jobs to hand the worker and the
// dialogs to open. Nothing here touches Slint, the disk or a process, so the
// tests drive a whole page with plan lines in hand.
//
// A page is a list of [Row]s which the view draws: text, a heading, a part's
// title, a tick (with an optional field at its right), a radio, a field, a
// button, a dropdown, a slider, each with icon buttons of its own (its acts).
// Export and Import are one page of two parts, which either word shows.
// A writing button or icon is greyed while any writing job runs, on every page.
//
// The plan a button runs is always the one it was shown: the job that writes
// carries the plan's id (Import, Undo) or the shown plan's size (Export, whose
// id has the zip's name in it and so is made again once the Save dialog has
// given one), and the operation refuses with `changed` when it is not the same.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

mod check;
mod history;
mod setup;

use super::setup::export;
use super::setup::import;
use super::setup::privacy;
use super::setup::view as setup_view;
use super::work::{ChooseOp, Event, Job, Pick, Tag};
use crate::settings::pages::PageId;
use crate::settings::{Args, Ask};
use crate::trayicon::Art;
use chatq_core::setupchoices;

/// The id of the Import half's title, which the window scrolls to when the
/// page is asked for by the word `import`.
pub const IMPORT_PART: &str = "part-import";
/// The two headings of the Import part that fold their rows away.
const EARLIER: &str = "fold:earlier";
const REPLACED: &str = "fold:replaced";
/// What a footer button's run ended with, by the row that says it: the window
/// brings it on view ([State::look]).
const EXPORT_DONE: &str = "export-done";
const EXPORT_ERROR: &str = "export-error";
const IMPORT_DONE: &str = "import-done";
const IMPORT_REFUSED: &str = "import-refused";
/// The Export part's line above its button (spec 3.4.2).
pub const ZIP_LINE: &str = "The zip holds your memory and, if ticked, your chats: whatever passed through their tools, secrets included. It is yours to carry; Chat Manager never uploads it.";
/// The Import part's trust line (spec 3.4.2).
pub const TRUST_LINE: &str =
    "Import only a zip you made: its hooks, scripts, plugins and MCP servers run as you.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Export,
    Import,
    Check,
    History,
    Setup,
}

impl Page {
    /// A Maintenance page's word, in any case; the group's head and the
    /// words of other pages are none.
    pub fn parse(word: &str) -> Option<Page> {
        PageId::parse(word)?.maint()
    }
}

// ---- rows ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Head,
    Tick,
    /// one of a group, only ever turned on: a click says `tick(id, true)`
    Radio,
    Field,
    Button,
    Gap,
    /// a label and a dropdown of its choices. A pick presses the choice's
    /// id; with `multi` it is a checklist and ticks it (settings/prefs.rs)
    Choice,
    /// a label and a slider whose stops are its choices, in order: the knob
    /// is at the one that is on, and letting go presses the stop's id
    Slider,
    /// the title of one of a page's two halves
    Part,
    /// a heading that is pressed to show or hide the rows under it: `on` while
    /// they are shown, `detail` how many they are
    Fold,
    /// what the desk device last said: `text` the link's address after its
    /// mark `icon`, `level` the battery, `detail` the version
    Facts,
    /// a transfer on its way: `text` its name, `level` the percent sent
    Progress,
    /// numbered steps side by side: each choice's `id` is its mark's name
    Steps,
    /// figures side by side, each over its word: each choice's `text` is the
    /// figure and its `id` the word. `text` and `tip` say them in a sentence
    Figures,
    /// the names of a table's columns: `text`, `value` and `detail`
    Cols,
    /// a row of a table: a tick, then `text`, `value` and `detail` in their
    /// columns
    Cells,
}

/// A choice of a Kind::Choice row, or a stop of a Kind::Slider one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub text: String,
    pub tip: String,
    pub on: bool,
    /// it is listed and cannot be picked
    pub off: bool,
}

/// An icon button of a row: after its control, or at the right edge of a row
/// that has none, where the icons of a page's rows stand in one column. A click
/// presses its id. Any row but a gap may have some.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Act {
    pub id: String,
    /// its name in kit/widgets.slint's `Icons.named`
    pub icon: &'static str,
    pub tip: String,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Normal,
    Dim,
    Warn,
    Error,
    Ok,
    /// fainter than dim: a mark of what nothing can be done about
    Faint,
}

/// A mark that says what some of a row's words would.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    /// its name in `Icons.named`
    pub mark: &'static str,
    pub tone: Tone,
    /// the words it stands for, its tooltip; "" where they are on screen
    /// after it
    pub tip: String,
    /// what comes after it: the second of two values
    pub after: String,
    /// a row with no icon button keeps the place of one, so the marks of a
    /// list stand in one column
    pub column: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    /// what a click, tick or edit says it was
    pub id: String,
    pub text: String,
    /// a second, dimmer piece of text at the right; in a field, what the
    /// empty box says
    pub detail: String,
    pub on: bool,
    /// a field's text
    pub value: String,
    pub tone: Tone,
    /// a button that writes: greyed while a writing job runs
    pub write: bool,
    /// a button that is what the page is for: it stands in the window's
    /// footer, beside Close, and not among the rows
    pub main: bool,
    pub enabled: bool,
    /// a field whose text is masked, and never read back by a drive
    pub secret: bool,
    /// a Kind::Choice row's choices, a Kind::Slider row's stops
    pub choices: Vec<Choice>,
    /// the row's icon buttons
    pub acts: Vec<Act>,
    /// the tooltip of the row's words
    pub tip: String,
    /// a Kind::Choice row that is a checklist
    pub multi: bool,
    /// a Kind::Choice row whose box takes the row's width, as a checklist's
    /// does
    pub wide: bool,
    /// a Kind::Radio row's picture, before its words; an empty one keeps the
    /// place, so the words of the rows line up
    pub face: Option<Arc<Art>>,
    /// the mark before the row's words, by its name in `Icons.named`; "" for
    /// none
    pub icon: &'static str,
    /// a Kind::Facts row's battery and a Kind::Progress row's percent
    pub level: Option<u8>,
    /// the tooltip of `icon`: the words it stands for
    pub icon_tip: &'static str,
    /// a mark after the row's `detail`; in a field, before its box
    pub sign: Option<Sign>,
}

impl Row {
    pub(crate) fn new(kind: Kind, text: &str) -> Row {
        Row {
            kind,
            text: text.to_string(),
            enabled: true,
            ..Row::default()
        }
    }

    pub(crate) fn text(text: &str) -> Row {
        Row::new(Kind::Text, text)
    }

    pub(crate) fn dim(text: &str) -> Row {
        Row::text(text).tone(Tone::Dim)
    }

    pub(crate) fn head(text: &str) -> Row {
        Row::new(Kind::Head, text)
    }

    pub(crate) fn gap() -> Row {
        Row::new(Kind::Gap, "")
    }

    pub(crate) fn tone(mut self, tone: Tone) -> Row {
        self.tone = tone;
        self
    }

    pub(crate) fn detail(mut self, detail: &str) -> Row {
        self.detail = detail.to_string();
        self
    }

    pub(crate) fn tip(mut self, tip: &str) -> Row {
        self.tip = tip.to_string();
        self
    }

    pub(crate) fn id(mut self, id: &str) -> Row {
        self.id = id.to_string();
        self
    }

    pub(crate) fn icon(mut self, icon: &'static str) -> Row {
        self.icon = icon;
        self
    }

    pub(crate) fn icon_tip(mut self, tip: &'static str) -> Row {
        self.icon_tip = tip;
        self
    }

    /// The mark `mark` that stands for `tip`.
    pub(crate) fn sign(mut self, mark: &'static str, tone: Tone, tip: &str) -> Row {
        self.sign = Some(Sign {
            mark,
            tone,
            tip: tip.to_string(),
            ..Sign::default()
        });
        self
    }

    /// What comes after the row's sign.
    pub(crate) fn after(mut self, words: &str) -> Row {
        if let Some(s) = &mut self.sign {
            s.after = words.to_string();
        }
        self
    }

    /// The sign stands where those of the rows with an icon button do.
    pub(crate) fn column(mut self) -> Row {
        if let Some(s) = &mut self.sign {
            s.column = true;
        }
        self
    }

    /// What a choice or slider row shows as chosen: the words of the choice
    /// that is on, or a dropdown's `detail` where it has one (a checklist says
    /// "12 of 18" there).
    pub fn shown(&self) -> &str {
        if self.kind == Kind::Choice && !self.detail.is_empty() {
            return &self.detail;
        }
        let on = self.choices.iter().find(|c| c.on);
        on.map_or("", |c| c.text.as_str())
    }

    fn tick(id: &str, text: &str, on: bool) -> Row {
        Row {
            id: id.to_string(),
            on,
            ..Row::new(Kind::Tick, text)
        }
    }

    fn field(id: &str, label: &str, value: &str) -> Row {
        Row {
            id: id.to_string(),
            value: value.to_string(),
            ..Row::new(Kind::Field, label)
        }
    }

    pub(crate) fn button(id: &str, text: &str, enabled: bool) -> Row {
        Row {
            id: id.to_string(),
            enabled,
            ..Row::new(Kind::Button, text)
        }
    }

    /// A button that writes.
    fn writer(id: &str, text: &str, enabled: bool) -> Row {
        Row {
            write: true,
            ..Row::button(id, text, enabled)
        }
    }

    /// The page's main button, in the footer.
    fn main(mut self) -> Row {
        self.main = true;
        self
    }

    /// A heading whose rows, `n` of them, show while `open`.
    pub(crate) fn fold(id: &str, text: &str, n: usize, open: bool) -> Row {
        Row {
            id: id.to_string(),
            on: open,
            ..Row::new(Kind::Fold, text)
        }
        .detail(&n.to_string())
    }

    /// One more icon button. `enabled` is the guard the click has: an icon
    /// says for itself whether a write greys it, since the row's own greying
    /// is for its control alone.
    pub(crate) fn with_act(
        mut self,
        id: &str,
        icon: &'static str,
        tip: &str,
        enabled: bool,
    ) -> Row {
        self.acts.push(Act {
            id: id.to_string(),
            icon,
            tip: tip.to_string(),
            enabled,
        });
        self
    }

    fn disabled(mut self) -> Row {
        self.enabled = false;
        self
    }
}

/// A size in words: `312 B`, `11.2 KB`, `4.0 MB`.
pub fn size_words(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.1} GB", b / KB / KB / KB)
    }
}

/// `2026-12-11T10:15:00Z` as `2026-12-11 10:15`; what is not in that shape as
/// it is.
pub fn when_words(iso: &str) -> String {
    match (iso.get(..10), iso.get(11..16)) {
        (Some(d), Some(t)) if iso.as_bytes().get(10) == Some(&b'T') => format!("{d} {t}"),
        _ => iso.to_string(),
    }
}

/// An install options field's words as the arguments of the install: spaces
/// part them, double quotes hold a word with spaces together.
pub fn split_args(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(cur);
    }
    words
}

/// [split_args]'s inverse: a word with a space gets quotes.
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.contains(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn n(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The state line of a plan with `blockers` (spec 3.4.2): who runs and what
/// to do, or *Ready.*; and whether it is ready. `to` is the verb that waits:
/// `import`, `undo`.
pub fn state_line(blockers: &[Value], to: &str) -> (String, bool) {
    let mut said = Vec::new();
    for b in blockers {
        let pids = list(b, "pids").len();
        let procs = plural(pids, "process", "processes");
        said.push(match s(b, "what") {
            "claude" => format!("Claude Code is running ({procs}): end those chats to {to}."),
            _ => format!("VS Code is running ({procs}): close it to {to}."),
        });
    }
    if said.is_empty() {
        ("Ready.".to_string(), true)
    } else {
        (said.join(" "), false)
    }
}

// ---- the Export part's state ------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolRow {
    pub id: String,
    pub source: String,
    pub ticked: bool,
    /// the install options as the user types them
    pub args: String,
}

impl ToolRow {
    /// Its id, and where it comes from if not winget's own source.
    fn label(&self) -> String {
        if self.source == "winget" {
            self.id.clone()
        } else {
            format!("{} ({})", self.id, self.source)
        }
    }
}

#[derive(Debug, Default)]
pub struct Export {
    pub history: bool,
    pub tools: Vec<ToolRow>,
    /// the PC's tool list has been answered for
    pub tools_read: bool,
    /// what the tool list says of itself when it is not a list
    pub tools_note: String,
    pub privacy: BTreeSet<String>,
    pub notes: String,
    pub plan: Option<Value>,
    pub include: BTreeSet<String>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

// ---- the Import part's state --------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earlier {
    pub name: String,
    pub made: String,
    pub source: String,
    pub undone: bool,
}

#[derive(Debug)]
pub struct UndoPlan {
    pub id: String,
    pub plan: Value,
}

#[derive(Debug, Default)]
pub struct Import {
    pub src: Option<PathBuf>,
    /// OLD, NEW: the command line's and the *maps to* fields'
    pub maps: Vec<(String, String)>,
    pub map_error: Option<String>,
    /// the ticked ids once the user has changed one; None the plan's own
    pub picks: Option<Vec<String>>,
    /// a *maps to* field changed and the plan not made again
    pub dirty: bool,
    pub planning: bool,
    pub plan: Option<Value>,
    pub refused: Option<String>,
    pub result: Option<Value>,
    pub earlier: Vec<Earlier>,
    pub undo: Option<UndoPlan>,
    pub undo_planning: bool,
    pub undo_result: Option<Value>,
}

/// Something the window must do, which the state cannot.
#[derive(Debug)]
pub enum Effect {
    Job(Job),
    Dialog(Dialog),
    /// the folder opens in Explorer, if it is there
    Open(PathBuf),
    /// a file opens through the shell's own open (the Setup page's Open when
    /// there is no `code`)
    OpenFile(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    SaveZip,
    OpenZip,
    OpenFolder,
    /// the History page's folder
    BackupFolder,
}

pub struct State {
    pub page: Page,
    /// a writing job runs
    pub writing: bool,
    /// the last progress line, or what the window is waiting for
    pub status: String,
    /// the last progress line that counted, for the footer's bar
    step: Option<Step>,
    pub export: Export,
    pub import: Import,
    pub history: history::History,
    pub check: check::Check,
    pub setup: setup::Setup,
    /// the row the window is to bring on view: a plan or an answer that came
    /// for a button of the footer, which may be pressed with the place it is
    /// shown at scrolled away. It stays until the page that has it is shown
    pub look: Option<&'static str>,
    /// the folds that are open
    open: BTreeSet<&'static str>,
    /// the Export / Import page has had its first visit
    carried: bool,
    root_by: String,
    exe: Option<PathBuf>,
    setup_dir: PathBuf,
    name: String,
}

impl State {
    /// The window as the command line opens it. `setup_dir` is `data/setup`,
    /// `date` is today's `yyyy-mm-dd` for the zip's default name.
    pub fn new(
        args: &Args,
        setup_dir: &Path,
        root_by: &str,
        exe: Option<PathBuf>,
        date: &str,
    ) -> State {
        let c = setupchoices::read(&setup_dir.join("choices.json"));
        let tools = c
            .tools
            .iter()
            .map(|t| ToolRow {
                id: t.id.clone(),
                source: t.source.clone(),
                ticked: true,
                args: join_args(&t.args),
            })
            .collect();
        let page = args
            .page
            .and_then(|p| p.target().maint())
            .unwrap_or_default();
        State {
            page,
            writing: false,
            status: String::new(),
            step: None,
            export: Export {
                tools,
                privacy: c.privacy.iter().cloned().collect(),
                notes: c.notes.clone(),
                ..Export::default()
            },
            import: Import {
                src: if page == Page::Import {
                    args.source.clone()
                } else {
                    None
                },
                maps: args.maps.clone(),
                map_error: args.map_error.clone(),
                ..Import::default()
            },
            history: history::History::new(&c, setup_dir),
            check: check::Check::default(),
            setup: setup::Setup::new(setup_view::managed_dir(), &c.token_saver),
            look: None,
            open: BTreeSet::new(),
            carried: false,
            root_by: root_by.to_string(),
            exe,
            setup_dir: setup_dir.to_path_buf(),
            name: format!("Chat-Manager-setup-{date}.zip"),
        }
    }

    /// The zip's default name for the Save dialog.
    pub fn default_name(&self) -> &str {
        &self.name
    }

    /// What the window asks when it opens: what the page it is on reads.
    pub fn start(&mut self) -> Vec<Effect> {
        let mut fx = self.shown_carry();
        fx.extend(self.shown_history());
        fx.extend(self.shown_check());
        fx.extend(self.shown_setup());
        fx
    }

    /// The Export / Import page's reads, asked for when it is first shown:
    /// the import's plan if it has a source, the earlier imports, the PC's
    /// tool list and, the slowest, the export's plan. Not before, since the export's plan reads all it would hold
    /// (18 s on one PC) and the worker does one job at a time, so any other
    /// page would wait for it.
    fn shown_carry(&mut self) -> Vec<Effect> {
        if !matches!(self.page, Page::Export | Page::Import)
            || std::mem::replace(&mut self.carried, true)
        {
            return Vec::new();
        }
        let export = self.replan_export();
        let mut fx = self.replan_import();
        fx.push(Effect::Job(Job::Earlier));
        fx.push(Effect::Job(Job::Tools));
        fx.extend(export);
        fx
    }

    /// The Setup page's view and project list, asked for when that page is
    /// first shown.
    fn shown_setup(&mut self) -> Vec<Effect> {
        if self.page == Page::Setup {
            self.setup.want()
        } else {
            Vec::new()
        }
    }

    /// The Check page's list, asked for when that page is shown and what it
    /// read has changed.
    fn shown_check(&mut self) -> Vec<Effect> {
        if self.page == Page::Check {
            self.check.want()
        } else {
            Vec::new()
        }
    }

    /// The History page's list, asked for when that page is first shown.
    fn shown_history(&mut self) -> Vec<Effect> {
        if self.page == Page::History {
            self.history.want_list()
        } else {
            Vec::new()
        }
    }

    /// The list at the window's left.
    pub fn go(&mut self, page: Page) -> Vec<Effect> {
        self.page = page;
        let mut fx = self.shown_carry();
        fx.extend(self.shown_history());
        fx.extend(self.shown_check());
        fx.extend(self.shown_setup());
        fx
    }

    /// A pick of the list at the window's left: a page, or one of Setup
    /// view's sections by its deep word (`setup:<section>`).
    pub fn pick(&mut self, id: &str) -> Vec<Effect> {
        if let Some(section) = id.strip_prefix("setup:") {
            self.page = Page::Setup;
            return self.setup.section(section);
        }
        match Page::parse(id) {
            Some(p) => self.go(p),
            None => Vec::new(),
        }
    }

    /// A second window's ask (3.4.1): the page switches; a source is planned
    /// as the command line would, unless a write runs.
    pub fn on_ask(&mut self, ask: &Ask) -> Vec<Effect> {
        if let Some(page) = ask.page.map(PageId::target).and_then(PageId::maint) {
            self.page = page;
        }
        match &ask.source {
            Some(src) if self.page == Page::Import && !self.writing => {
                self.import.src = Some(src.clone());
                self.import.result = None;
                self.import.plan = None;
                self.import.picks = None;
                self.import.refused = None;
                if self.carried {
                    self.replan_import()
                } else {
                    self.shown_carry()
                }
            }
            _ => {
                let mut fx = self.shown_carry();
                fx.extend(self.shown_history());
                fx.extend(self.shown_check());
                fx.extend(self.shown_setup());
                fx
            }
        }
    }

    fn job(&mut self, job: Job) -> Effect {
        if job.writes() {
            self.writing = true;
        }
        Effect::Job(job)
    }

    /// The effects of a page that does not go through [State::job]: a job
    /// that writes among them sets `writing` all the same.
    fn marked(&mut self, fx: Vec<Effect>) -> Vec<Effect> {
        if fx.iter().any(|e| matches!(e, Effect::Job(j) if j.writes())) {
            self.writing = true;
        }
        fx
    }

    // ---- export ----------------------------------------------------------

    fn export_options(&self, out: PathBuf) -> export::Options {
        export::Options {
            out,
            history: self.export.history,
            include: self.export.include.iter().cloned().collect(),
            exe: self.exe.clone(),
        }
    }

    fn replan_export(&mut self) -> Vec<Effect> {
        // a write that runs has the line, and this waits behind it
        if !self.writing {
            self.status = "Looking at what the export would hold...".into();
        }
        let opts = self.export_options(self.setup_dir.join(&self.name));
        vec![Effect::Job(Job::ExportPlan(opts))]
    }

    /// The ticked tools as `setup choose --tools` takes them.
    pub fn tools_json(&self) -> String {
        let tools: Vec<Value> = self
            .export
            .tools
            .iter()
            .filter(|t| t.ticked)
            .map(|t| json!({"id": t.id, "source": t.source, "args": split_args(&t.args)}))
            .collect();
        Value::Array(tools).to_string()
    }

    /// The tools and the notes as they stand, written to the choices, before
    /// a plan reads them.
    fn commit_choices(&self) -> Vec<Effect> {
        vec![
            Effect::Job(Job::Choose(ChooseOp::Tools(self.tools_json()))),
            Effect::Job(Job::Choose(ChooseOp::Notes(self.export.notes.clone()))),
        ]
    }

    fn shown_size(&self) -> (u64, u64) {
        self.export
            .plan
            .as_ref()
            .map_or((0, 0), super::work::found_size)
    }

    // ---- import ----------------------------------------------------------

    /// The options of the import as the page stands.
    pub fn import_options(&self) -> Option<import::Options> {
        Some(import::Options {
            src: self.import.src.clone()?,
            maps: self.import.maps.clone(),
            pick: self.import.picks.clone(),
            root_by: self.root_by.clone(),
        })
    }

    fn replan_import(&mut self) -> Vec<Effect> {
        let Some(opts) = self.import_options() else {
            return Vec::new();
        };
        self.import.planning = true;
        self.import.dirty = false;
        self.status = "Reading the setup...".into();
        vec![Effect::Job(Job::ImportPlan(opts))]
    }

    /// Whether the Import button is on: a plan with nothing running that
    /// blocks it, nothing waiting to be planned again, something ticked,
    /// and no write running or just done (spec 3.4.2: enabled only on
    /// *Ready.*).
    pub fn import_enabled(&self) -> bool {
        let i = &self.import;
        !self.writing
            && !i.dirty
            && !i.planning
            && i.result.is_none()
            && i.plan
                .as_ref()
                .is_some_and(|p| ready(p, "import") && !picked_ids(p).is_empty())
    }

    // ---- what the user does ----------------------------------------------

    pub fn press(&mut self, id: &str) -> Vec<Effect> {
        if let Some(fx) = self.history.press(id, self.writing, &mut self.status) {
            return self.marked(fx);
        }
        if let Some(fx) = self.check.press(id, self.writing, &mut self.status) {
            return self.marked(fx);
        }
        if let Some(fx) = self.setup.press(id, self.writing, &mut self.status) {
            return self.marked(fx);
        }
        match id {
            "take-pc" => {
                self.check.stale();
                let mut fx = vec![Effect::Job(Job::Choose(ChooseOp::FromThisPc))];
                fx.extend(self.replan_export());
                fx
            }
            "export-save" if !self.writing && self.export.plan.is_some() => {
                vec![Effect::Dialog(Dialog::SaveZip)]
            }
            "choose-zip" if !self.writing => vec![Effect::Dialog(Dialog::OpenZip)],
            "choose-dir" if !self.writing => vec![Effect::Dialog(Dialog::OpenFolder)],
            "again" | "replan-maps" if !self.writing => self.replan_import(),
            "import" if self.import_enabled() => {
                let (Some(opts), Some(plan_id)) = (
                    self.import_options(),
                    self.import
                        .plan
                        .as_ref()
                        .map(|p| s(p, "planId").to_string()),
                ) else {
                    return Vec::new();
                };
                self.status = "Importing...".into();
                vec![self.job(Job::ImportRun { opts, plan_id })]
            }
            "undo-last" if !self.writing => {
                let name = self
                    .import
                    .result
                    .as_ref()
                    .map(|r| s(r, "backup"))
                    .and_then(|b| Path::new(b).file_name())
                    .map(|f| f.to_string_lossy().into_owned());
                match name {
                    Some(name) => self.plan_undo(name),
                    None => Vec::new(),
                }
            }
            "undo-run" if !self.writing => {
                let Some(u) = &self.import.undo else {
                    return Vec::new();
                };
                if !ready(&u.plan, "undo") {
                    return Vec::new();
                }
                let (id, plan_id) = (u.id.clone(), s(&u.plan, "planId").to_string());
                self.status = "Undoing the import...".into();
                vec![self.job(Job::UndoRun { id, plan_id })]
            }
            "undo-cancel" => {
                self.import.undo = None;
                Vec::new()
            }
            EARLIER | REPLACED => {
                let fold = if id == EARLIER { EARLIER } else { REPLACED };
                if !self.open.remove(fold) {
                    self.open.insert(fold);
                }
                Vec::new()
            }
            _ => match id.strip_prefix("undo:") {
                Some(name) if !self.writing => self.plan_undo(name.to_string()),
                _ => Vec::new(),
            },
        }
    }

    fn plan_undo(&mut self, name: String) -> Vec<Effect> {
        self.import.undo = None;
        self.import.undo_planning = true;
        self.status = "Looking at what the undo would do...".into();
        vec![Effect::Job(Job::UndoPlan(name))]
    }

    /// A dialog answered; `path` is None for Cancel.
    pub fn dialog_done(&mut self, d: Dialog, path: Option<PathBuf>) -> Vec<Effect> {
        let Some(path) = path else {
            return Vec::new();
        };
        match d {
            Dialog::SaveZip => {
                let mut fx = self.commit_choices();
                let shown = self.shown_size();
                let opts = self.export_options(path);
                self.export.result = None;
                self.export.error = None;
                self.status = "Exporting...".into();
                fx.push(self.job(Job::ExportRun { opts, shown }));
                fx
            }
            Dialog::BackupFolder => self.history.picked(&path),
            Dialog::OpenZip | Dialog::OpenFolder => {
                self.import.src = Some(path);
                self.import.result = None;
                self.import.plan = None;
                self.import.picks = None;
                self.import.refused = None;
                self.import.undo = None;
                self.import.undo_result = None;
                self.replan_import()
            }
        }
    }

    pub fn tick(&mut self, id: &str, on: bool) -> Vec<Effect> {
        if let Some(fx) = self.history.tick(id, on) {
            return fx;
        }
        // a switch of Setup view: its plan only, never while a write runs
        if let Some(fx) = self.setup.tick(id, on, self.writing) {
            return self.marked(fx);
        }
        if let Some(item) = check::Check::tick_item(id) {
            // a tick of the Check page is a choice, as the Export part's is
            if on {
                self.export.privacy.insert(item.to_string());
            } else {
                self.export.privacy.remove(item);
            }
            let mut fx = vec![Effect::Job(Job::Choose(ChooseOp::Item(
                item.to_string(),
                on,
            )))];
            fx.extend(self.check.after_tick());
            return fx;
        }
        if id == "history" {
            self.export.history = on;
            return self.replan_export();
        }
        if let Some(tool) = id.strip_prefix("tool:") {
            if let Some(t) = self.export.tools.iter_mut().find(|t| t.id == tool) {
                t.ticked = on;
            }
            let mut fx = self.commit_choices();
            fx.extend(self.replan_export());
            return fx;
        }
        if let Some(item) = id.strip_prefix("priv:") {
            self.check.stale();
            if on {
                self.export.privacy.insert(item.to_string());
            } else {
                self.export.privacy.remove(item);
            }
            let mut fx = vec![Effect::Job(Job::Choose(ChooseOp::Item(
                item.to_string(),
                on,
            )))];
            fx.extend(self.replan_export());
            return fx;
        }
        if let Some(path) = id.strip_prefix("inc:") {
            if on {
                self.export.include.insert(path.to_string());
            } else {
                self.export.include.remove(path);
            }
            return self.replan_export();
        }
        if let Some(pick) = id.strip_prefix("pick:")
            && let Some(plan) = &self.import.plan
        {
            let mut ids = self
                .import
                .picks
                .clone()
                .unwrap_or_else(|| picked_ids(plan));
            ids.retain(|i| i != pick);
            if on {
                ids.push(pick.to_string());
            }
            self.import.picks = Some(ids);
            return self.replan_import();
        }
        Vec::new()
    }

    /// A field changed, key by key: kept, nothing asked yet.
    pub fn edit(&mut self, id: &str, text: &str) {
        if id == "notes" {
            self.export.notes = text.to_string();
        } else if let Some(tool) = id.strip_prefix("tool-args:") {
            if let Some(t) = self.export.tools.iter_mut().find(|t| t.id == tool) {
                t.args = text.to_string();
            }
        } else if let Some(old) = id.strip_prefix("map:") {
            self.import.maps.retain(|(o, _)| o != old);
            if !text.trim().is_empty() {
                self.import
                    .maps
                    .push((old.to_string(), text.trim().to_string()));
            }
            self.import.dirty = true;
        }
    }

    /// Enter in a field: the change is asked for now.
    pub fn accept(&mut self, id: &str, text: &str) -> Vec<Effect> {
        self.edit(id, text);
        if id == "notes" || id.starts_with("tool-args:") {
            let mut fx = self.commit_choices();
            fx.extend(self.replan_export());
            fx
        } else if id.starts_with("map:") && !self.writing {
            self.replan_import()
        } else {
            Vec::new()
        }
    }

    // ---- what the worker says --------------------------------------------

    pub fn on_event(&mut self, ev: &Event) -> Vec<Effect> {
        let line = &ev.line;
        if !super::out::is_outcome(line) {
            self.status = progress_words(line);
            self.step = step_of(line);
            return Vec::new();
        }
        let outcome = s(line, "outcome");
        let error = || s(line, "error").to_string();
        let mut fx = Vec::new();
        match ev.tag {
            Tag::Tools => match outcome {
                "tools" => {
                    self.export.tools_read = true;
                    for t in list(line, "list") {
                        let id = s(t, "id");
                        if !self.export.tools.iter().any(|r| r.id == id) {
                            self.export.tools.push(ToolRow {
                                id: id.to_string(),
                                source: s(t, "source").to_string(),
                                ticked: false,
                                args: String::new(),
                            });
                        }
                    }
                    self.export.tools_note.clear();
                }
                _ => {
                    self.export.tools_read = true;
                    self.export.tools_note = error();
                }
            },
            Tag::ExportPlan => {
                self.status.clear();
                if outcome == "plan" {
                    self.export.plan = Some(line.clone());
                    self.export.error = None;
                } else {
                    self.export.plan = None;
                    self.export.error = Some(error());
                }
            }
            Tag::ExportRun => {
                self.writing = false;
                self.status.clear();
                match outcome {
                    "exported" => self.export.result = Some(line.clone()),
                    _ => self.export.error = Some(error()),
                }
            }
            Tag::Choose => match outcome {
                "changed" => {
                    if let Some(p) = line.get("privacy").and_then(Value::as_array) {
                        self.export.privacy = p
                            .iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect();
                    }
                }
                _ => self.export.error = Some(error()),
            },
            Tag::ImportPlan => {
                self.import.planning = false;
                self.status.clear();
                if outcome == "plan" {
                    self.import.plan = Some(line.clone());
                    self.import.refused = None;
                } else {
                    self.import.plan = None;
                    self.import.refused = Some(error());
                }
            }
            Tag::ImportRun => {
                self.writing = false;
                self.status.clear();
                match outcome {
                    "imported" | "partly" => {
                        self.import.result = Some(line.clone());
                        // Import may have written privacy values
                        self.check.stale();
                        fx.push(Effect::Job(Job::Earlier));
                    }
                    "changed" => {
                        self.import.refused = Some(error());
                        fx.extend(self.replan_import());
                    }
                    _ => self.import.refused = Some(error()),
                }
            }
            Tag::Earlier => {
                self.import.earlier = list(line, "list")
                    .iter()
                    .map(|e| Earlier {
                        name: s(e, "name").to_string(),
                        made: s(e, "made").to_string(),
                        source: s(e, "source").to_string(),
                        undone: e.get("undone").and_then(Value::as_bool).unwrap_or(false),
                    })
                    .collect();
            }
            Tag::UndoPlan => {
                self.import.undo_planning = false;
                self.status.clear();
                if outcome == "plan" {
                    self.import.undo = Some(UndoPlan {
                        id: s(line, "import").to_string(),
                        plan: line.clone(),
                    });
                } else {
                    self.import.undo_result = Some(line.clone());
                }
            }
            Tag::UndoRun => {
                self.writing = false;
                self.status.clear();
                self.import.undo = None;
                self.import.undo_result = Some(line.clone());
                fx.push(Effect::Job(Job::Earlier));
            }
            Tag::HistoryList
            | Tag::HistorySet
            | Tag::BackupRun
            | Tag::RestorePlan
            | Tag::RestoreRun => {
                if matches!(ev.tag, Tag::BackupRun | Tag::RestoreRun) {
                    self.writing = false;
                }
                if matches!(ev.tag, Tag::HistorySet | Tag::BackupRun) {
                    // the history row of the Check page reads these
                    self.check.stale();
                }
                self.status.clear();
                fx = self.history.on_event(ev);
            }
            Tag::CheckRun | Tag::ApplyPlan | Tag::ApplyRun => {
                if ev.tag == Tag::ApplyRun {
                    self.writing = false;
                }
                self.status.clear();
                fx = self.check.on_event(ev);
            }
            Tag::SetupView | Tag::SetupProjects | Tag::SetupDetails | Tag::SetupOpen => {
                self.status.clear();
                fx = self.setup.on_event(ev, &mut self.status);
            }
            Tag::SwitchPlan | Tag::SwitchRun => {
                if ev.tag == Tag::SwitchRun {
                    self.writing = false;
                }
                self.status.clear();
                fx = self.setup.on_event(ev, &mut self.status);
            }
            Tag::Saver => {
                self.writing = false;
                self.status.clear();
                // the Check page's saver row reads the choice and the plugin
                self.check.stale();
                fx = self.setup.on_event(ev, &mut self.status);
            }
        }
        let look = match ev.tag {
            Tag::ExportRun if self.export.error.is_some() => Some(EXPORT_ERROR),
            Tag::ExportRun => Some(EXPORT_DONE),
            Tag::ImportRun if self.import.refused.is_some() => Some(IMPORT_REFUSED),
            Tag::ImportRun => Some(IMPORT_DONE),
            Tag::ApplyPlan | Tag::ApplyRun => self.check.look(),
            Tag::BackupRun => self.history.look(),
            _ => None,
        };
        // one still to be shown is not put out by an answer that has none
        self.look = look.or(self.look);
        fx
    }

    /// The counted step the status line now says, if it says one: whatever
    /// else is written there puts the bar away.
    pub fn progress(&self) -> Option<&Step> {
        self.step.as_ref().filter(|s| s.said == self.status)
    }

    // ---- the page's rows ---------------------------------------------------

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = match self.page {
            Page::History => self.history.rows(self.writing),
            Page::Check => self.check.rows(self.writing, &self.export.privacy),
            Page::Setup => self.setup.rows(),
            // one page, both halves: which word brought the window here only
            // says where it is scrolled to
            Page::Export | Page::Import => {
                let part = |id: &str, words: &str| Row {
                    id: id.to_string(),
                    ..Row::new(Kind::Part, words)
                };
                let mut rows = vec![part("part-export", "Export")];
                rows.extend(self.export_rows());
                rows.push(part(IMPORT_PART, "Import"));
                rows.extend(self.import_rows());
                rows
            }
        };
        // a writing button is greyed while any writing job runs
        if self.writing {
            for r in rows.iter_mut().filter(|r| r.write) {
                r.enabled = false;
            }
        }
        rows
    }

    fn export_rows(&self) -> Vec<Row> {
        let e = &self.export;
        let mut r = vec![
            Row::tick("history", "Include chat history (for /resume)", e.history),
            Row::gap(),
        ];
        let choices = e.tools.iter().map(|t| Choice {
            id: format!("tool:{}", t.id),
            text: t.label(),
            on: t.ticked,
            ..Choice::default()
        });
        let mut tools = checklist("tools", "Tools to install", choices.collect()).tip(
            "Tick the tools the new PC should get. Each one ticked has a box for its install options, e.g. --location C:\\pwsh7.",
        );
        if !e.tools_read && !e.tools.iter().any(|t| t.ticked) {
            tools = tools.detail("Looking...");
        }
        if e.tools.is_empty() {
            // nothing to open yet, or at all
            tools = tools.disabled();
        }
        r.push(tools);
        if !e.tools_note.is_empty() {
            r.push(Row::text(&e.tools_note).tone(Tone::Warn));
        }
        for t in e.tools.iter().filter(|t| t.ticked) {
            r.push(
                Row::field(&format!("tool-args:{}", t.id), &t.label(), &t.args)
                    .detail("Install options"),
            );
        }
        r.push(privacy_list(&e.privacy));
        r.push(Row::button("take-pc", "Take this PC's values", true));
        r.push(Row::gap());
        r.push(Row::field("notes", "Notes for the new PC", &e.notes));
        r.push(Row::gap());
        r.push(Row::head("What the export holds"));
        match &e.plan {
            Some(p) => r.extend(export_plan_rows(p, &e.include)),
            None if e.error.is_none() => r.push(Row::dim("Looking...")),
            None => {}
        }
        if let Some(err) = &e.error {
            r.push(Row::text(err).tone(Tone::Error).id(EXPORT_ERROR));
        }
        r.push(Row::gap());
        r.push(Row::text(ZIP_LINE).tone(Tone::Warn));
        r.push(
            Row::writer(
                "export-save",
                "Export...",
                e.plan.is_some() && !self.writing,
            )
            .main(),
        );
        if let Some(done) = &e.result {
            let saved = format!("Saved {}", s(done, "zip"));
            r.push(Row::text(&saved).tone(Tone::Ok).id(EXPORT_DONE));
            r.push(Row::text(&format!(
                "{} files, {}",
                n(done, "files"),
                size_words(n(done, "bytes"))
            )));
            r.push(Row::text(&format!("SHA-256: {}", s(done, "sha256"))));
            r.push(Row::dim(
                "Compare it with the one Import shows on the other PC.",
            ));
            let out = list(done, "leftOut").len();
            if out > 0 {
                r.push(Row::dim(&format!(
                    "{} left out of the zip.",
                    plural(out, "file or folder was", "files and folders were")
                )));
            }
        }
        r
    }

    fn import_rows(&self) -> Vec<Row> {
        let i = &self.import;
        let mut r = vec![
            Row::button("choose-zip", "Choose .zip...", !self.writing).with_act(
                "choose-dir",
                "folder",
                "Choose folder...: a setup that is already extracted",
                !self.writing,
            ),
            Row::text(TRUST_LINE).tone(Tone::Warn),
        ];
        if let Some(e) = &i.map_error {
            r.push(Row::text(e).tone(Tone::Error));
        }
        match &i.src {
            Some(src) => r.push(Row::text(&format!("Source: {}", src.display()))),
            None => r.push(Row::dim(
                "Choose the .zip you made on the other PC, or the folder it was extracted to.",
            )),
        }
        if let Some(e) = &i.refused {
            r.push(Row::text(e).tone(Tone::Error).id(IMPORT_REFUSED));
        }
        if i.planning && i.plan.is_none() {
            r.push(Row::dim("Reading the setup..."));
        }
        if let Some(p) = &i.plan {
            r.extend(self.plan_rows(p));
        }
        if let Some(done) = &i.result {
            r.extend(import_result_rows(done, self.writing));
        }
        if let Some(u) = &i.undo_result {
            r.extend(undo_result_rows(u));
        }
        if let Some(u) = &i.undo {
            r.extend(self.undo_rows(u));
        }
        r.push(Row::gap());
        let open = self.open.contains(EARLIER);
        if i.earlier.is_empty() {
            r.push(Row::dim("No earlier imports."));
        } else {
            r.push(Row::fold(EARLIER, "Earlier imports", i.earlier.len(), open));
        }
        for e in i.earlier.iter().filter(|_| open) {
            let state = if e.undone { "undone" } else { "can be undone" };
            let mut row = Row::text(&format!("{}  {}  {}", when_words(&e.made), e.source, state))
                .detail(&e.name);
            if !e.undone {
                let id = format!("undo:{}", e.name);
                row = row.with_act(&id, "undo", "Undo...", !self.writing);
            }
            r.push(row);
        }
        r
    }

    fn plan_rows(&self, p: &Value) -> Vec<Row> {
        let i = &self.import;
        let mut r = Vec::new();
        match p.get("sha256").and_then(Value::as_str) {
            Some(h) => r.push(Row::text(&format!("SHA-256: {h}"))),
            None => r.push(Row::dim("A folder: it has no checksum.")),
        }
        let (words, ready) = state_line(list(p, "blockers"), "import");
        r.push(
            Row::text(&words)
                .tone(if ready { Tone::Ok } else { Tone::Warn })
                .with_act("again", "refresh", "Check again", !self.writing),
        );

        // the projects whose folder is not here, each with its maps-to field
        let missing: Vec<&str> = list(p, "missing").iter().map(|m| s(m, "path")).collect();
        let mut fields: Vec<(String, String)> = missing
            .iter()
            .map(|path| {
                let to = i
                    .maps
                    .iter()
                    .find(|(o, _)| o == path)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_default();
                (path.to_string(), to)
            })
            .collect();
        for (old, new) in &i.maps {
            if !fields.iter().any(|(o, _)| o == old) {
                fields.push((old.clone(), new.clone()));
            }
        }
        if !fields.is_empty() {
            r.push(Row::gap());
            r.push(Row::head("Projects whose folder is not here"));
            for (old, new) in &fields {
                let field = Row::field(&format!("map:{old}"), old, new);
                r.push(field.sign("arrow", Tone::Dim, "maps to"));
            }
            r.push(
                Row::button(
                    "replan-maps",
                    "Plan again with these folders",
                    !self.writing,
                )
                .detail(if i.dirty {
                    "changed, not planned yet"
                } else {
                    ""
                }),
            );
        }

        r.push(Row::gap());
        r.push(Row::head("What the import would write"));
        let files = list(p, "files");
        for g in list(p, "groups") {
            let id = s(g, "id");
            let of: Vec<&Value> = files.iter().filter(|f| s(f, "group") == id).collect();
            let bytes: u64 = of.iter().map(|f| n(f, "bytes")).sum();
            r.push(Row::tick(
                &format!("pick:{id}"),
                &format!(
                    "{id}  ({}, {})",
                    plural(of.len(), "file", "files"),
                    size_words(bytes)
                ),
                g.get("pick").and_then(Value::as_bool).unwrap_or(false),
            ));
        }
        for m in list(p, "maps") {
            let (key, to, by) = (s(m, "key"), s(m, "to"), s(m, "by"));
            let said = format!("Project {key} moves to {to} ({by})");
            r.push(
                Row::dim(&format!("Project {key}"))
                    .sign("arrow", Tone::Dim, &said)
                    .after(&format!("{to} ({by})")),
            );
        }
        let cm = &p["chatManager"];
        if cm["installed"] == false {
            r.push(Row::dim(&format!(
                "Chat Manager is not installed here (root {}, found by {}).",
                s(cm, "root"),
                s(cm, "by")
            )));
        }
        for k in list(cm, "keys") {
            r.push(
                Row::tick(
                    &format!("pick:c:{}", s(k, "key")),
                    &format!("Chat Manager setting {}", s(k, "key")),
                    k.get("pick").and_then(Value::as_bool).unwrap_or(false),
                )
                .detail(&k["here"].to_string())
                .sign(
                    "arrow",
                    Tone::Dim,
                    &format!("here {}, zip {}", k["here"], k["zip"]),
                )
                .after(&k["zip"].to_string()),
            );
        }
        // the two checklists, as the Export part has them
        let installs = list(p, "installs").iter().map(|ins| {
            let what = format!("{}: {}", s(ins, "kind"), s(ins, "what"));
            let pick = |more: &str, tip: &str, off: bool| Choice {
                id: format!("pick:{}", s(ins, "id")),
                text: format!("{what}  {more}"),
                tip: tip.to_string(),
                on: !off && ins.get("pick").and_then(Value::as_bool).unwrap_or(false),
                off,
            };
            match ins.get("skip").and_then(Value::as_str) {
                Some(why) => pick(&format!("not done: {why}"), why, true),
                None => pick(s(ins, "command"), s(ins, "command"), false),
            }
        });
        let installs = checklist("installs", "Tools to install", installs.collect());
        let items = list(p, "privacy").iter().map(|item| Choice {
            id: format!("pick:{}", s(item, "id")),
            text: s(item, "text").to_string(),
            // the list cuts a long one
            tip: format!("{} (here now: {})", s(item, "text"), s(item, "state")),
            on: item.get("pick").and_then(Value::as_bool).unwrap_or(false),
            off: false,
        });
        let items = checklist("import-privacy", "Privacy and updates", items.collect());
        if !installs.choices.is_empty() || !items.choices.is_empty() {
            r.push(Row::gap());
        }
        if !installs.choices.is_empty() {
            r.push(installs.tip("Each one ticked is installed by the command beside it."));
            if !s(p, "installersAsk").is_empty() {
                r.push(Row::dim(s(p, "installersAsk")));
            }
        }
        if !items.choices.is_empty() {
            r.push(items);
        }
        // each replaced file, its size and time here and in the zip
        let replaced: Vec<&Value> = files
            .iter()
            .filter(|f| {
                f.get("pick").and_then(Value::as_bool) == Some(true)
                    && matches!(s(f, "action"), "replace" | "merge")
            })
            .collect();
        if !replaced.is_empty() {
            r.push(Row::gap());
            r.push(Row::fold(
                REPLACED,
                "Files this import replaces",
                replaced.len(),
                self.open.contains(REPLACED),
            ));
        }
        for f in replaced
            .into_iter()
            .filter(|_| self.open.contains(REPLACED))
        {
            let here = &f["here"];
            let zip = &f["zip"];
            r.push(
                Row::text(&format!("{}  {}", s(f, "action"), s(f, "target"))).detail(&format!(
                    "here {} {}; zip {} {}",
                    size_words(n(here, "bytes")),
                    when_words(s(here, "modified")),
                    size_words(n(zip, "bytes")),
                    when_words(s(zip, "modified"))
                )),
            );
        }
        for line in list(p, "todo") {
            if let Some(t) = line.as_str() {
                r.push(Row::dim(t));
            }
        }
        r.push(Row::writer("import", "Import", self.import_enabled()).main());
        r
    }

    fn undo_rows(&self, u: &UndoPlan) -> Vec<Row> {
        let p = &u.plan;
        let files = list(p, "files");
        let aside = files
            .iter()
            .filter(|f| s(f, "action") == "move aside")
            .count();
        let back = files
            .iter()
            .filter(|f| s(f, "action") == "put back")
            .count();
        let changed = files
            .iter()
            .filter(|f| f.get("changedSince").and_then(Value::as_bool) == Some(true))
            .count();
        let (words, ready) = state_line(list(p, "blockers"), "undo");
        let mut r = vec![
            Row::gap(),
            Row::head(&format!("Undo {}", u.id)),
            Row::text(&format!(
                "{} put back, {} moved aside.",
                plural(back, "file", "files"),
                plural(aside, "file", "files")
            )),
        ];
        if changed > 0 {
            r.push(
                Row::text(&format!(
                    "{} changed since the import; each is kept in its own folder first.",
                    plural(changed, "file", "files")
                ))
                .tone(Tone::Warn),
            );
        }
        r.push(Row::text(&words).tone(if ready { Tone::Ok } else { Tone::Warn }));
        r.push(
            Row::writer("undo-run", "Undo", ready && !self.writing).with_act(
                "undo-cancel",
                "close",
                "Cancel",
                true,
            ),
        );
        r
    }
}

/// Whether a plan (an import's or an undo's) has nothing blocking it.
pub fn ready(plan: &Value, to: &str) -> bool {
    state_line(list(plan, "blockers"), to).1
}

/// The ids ticked in a plan: file groups, installs that will be done,
/// Chat Manager's keys (`c:<key>`) and privacy items (`p:<id>`), as `--pick`
/// takes them (spec 4.3).
pub fn picked_ids(plan: &Value) -> Vec<String> {
    let on = |v: &Value| v.get("pick").and_then(Value::as_bool) == Some(true);
    let mut ids: Vec<String> = Vec::new();
    ids.extend(
        list(plan, "groups")
            .iter()
            .filter(|g| on(g))
            .map(|g| s(g, "id").to_string()),
    );
    ids.extend(
        list(plan, "installs")
            .iter()
            .filter(|i| on(i) && i.get("skip").is_none_or(Value::is_null))
            .map(|i| s(i, "id").to_string()),
    );
    ids.extend(
        list(&plan["chatManager"], "keys")
            .iter()
            .filter(|k| on(k))
            .map(|k| format!("c:{}", s(k, "key"))),
    );
    ids.extend(
        list(plan, "privacy")
            .iter()
            .filter(|p| on(p))
            .map(|p| s(p, "id").to_string()),
    );
    ids
}

/// The privacy and update items as the Export part's checklist, each with its
/// words, which the list may cut, and its scope word for a tip.
fn privacy_list(chosen: &BTreeSet<String>) -> Row {
    let choices = privacy::CATALOG
        .iter()
        .map(|item| Choice {
            id: format!("priv:{}", item.id),
            text: item.words.to_string(),
            tip: format!("{} ({})", item.words, item.scope.word()),
            on: chosen.contains(item.id),
            off: false,
        })
        .collect();
    checklist("privacy", "Privacy and updates", choices)
}

/// A dropdown of ticks, its box saying how many are on of those that can be.
fn checklist(id: &str, label: &str, choices: Vec<Choice>) -> Row {
    let on = choices.iter().filter(|c| c.on).count();
    let of = choices.iter().filter(|c| !c.off).count();
    let shown = match on {
        0 => "None".to_string(),
        n if n == of => "All".to_string(),
        n => format!("{n} of {of}"),
    };
    Row {
        id: id.into(),
        multi: true,
        choices,
        ..Row::new(Kind::Choice, label)
    }
    .detail(&shown)
}

fn export_plan_rows(p: &Value, include: &BTreeSet<String>) -> Vec<Row> {
    let mut r = Vec::new();
    for g in list(p, "groups") {
        r.push(Row::text(s(g, "id")).detail(&format!(
            "{}, {}",
            plural(n(g, "files") as usize, "file", "files"),
            size_words(n(g, "bytes"))
        )));
    }
    r.push(Row::text(&format!(
        "{} in all, {}",
        plural(n(p, "files") as usize, "file", "files"),
        size_words(n(p, "bytes"))
    )));
    let left = list(p, "leftOut");
    if !left.is_empty() {
        r.push(Row::gap());
        r.push(Row::head("Left out"));
    }
    for l in left {
        let size = l
            .get("bytes")
            .and_then(Value::as_u64)
            .map(|b| format!(" ({})", size_words(b)))
            .unwrap_or_default();
        let text = format!("{}  {}{size}", s(l, "path"), s(l, "why"));
        if l.get("flagged").and_then(Value::as_bool) == Some(true) {
            // a flagged file has an Include anyway tick, off unless chosen
            r.push(
                Row::tick(
                    &format!("inc:{}", s(l, "path")),
                    &text,
                    include.contains(s(l, "path")),
                )
                .detail("Include anyway"),
            );
        } else {
            r.push(Row::text(&text));
        }
    }
    let stripped = list(p, "stripped");
    if !stripped.is_empty() {
        r.push(Row::gap());
        r.push(Row::head("Taken out of files"));
    }
    for t in stripped {
        r.push(Row::text(&format!("{}  {}", s(t, "path"), s(t, "what"))));
    }
    for note in list(p, "notes") {
        if let Some(t) = note.as_str() {
            r.push(Row::dim(t));
        }
    }
    r
}

fn import_result_rows(done: &Value, writing: bool) -> Vec<Row> {
    let ok = s(done, "outcome") == "imported";
    let f = &done["files"];
    let (new, replaced, merged, kept) = (n(f, "new"), n(f, "replace"), n(f, "merge"), n(f, "kept"));
    let said =
        format!("{new} new, {replaced} replaced, {merged} merged, {kept} kept as they were.");
    let counts = [
        ("new", new),
        ("replaced", replaced),
        ("merged", merged),
        ("kept", kept),
    ];
    let mut r = vec![
        Row::gap(),
        Row::head(if ok { "Imported" } else { "Imported, partly" }).id(IMPORT_DONE),
        Row {
            choices: counts
                .into_iter()
                .map(|(word, figure)| Choice {
                    id: word.to_string(),
                    text: figure.to_string(),
                    ..Choice::default()
                })
                .collect(),
            ..Row::new(Kind::Figures, &said)
        }
        .tip(&said)
        .tone(if ok { Tone::Ok } else { Tone::Warn }),
    ];
    for t in list(done, "said") {
        if let Some(t) = t.as_str() {
            r.push(Row::text(t));
        }
    }
    let applied = list(done, "privacy")
        .iter()
        .filter(|i| i["ok"].as_bool().unwrap_or(false))
        .count();
    if applied > 0 {
        r.push(Row::text(&format!(
            "Privacy and updates: {} written.",
            plural(applied, "item", "items")
        )));
    }
    for fail in list(done, "failed") {
        r.push(
            Row::text(&format!(
                "{}: {} - {}",
                s(fail, "step"),
                s(fail, "what"),
                s(fail, "why")
            ))
            .tone(Tone::Error),
        );
    }
    for t in list(done, "notes").iter().chain(list(done, "todo")) {
        if let Some(t) = t.as_str() {
            r.push(Row::dim(t));
        }
    }
    r.push(Row::writer("undo-last", "Undo this import", !writing));
    r
}

fn undo_result_rows(u: &Value) -> Vec<Row> {
    match s(u, "outcome") {
        "undone" => vec![
            Row::gap(),
            Row::text(&format!(
                "Undone: {} put back, {} moved aside to {}.",
                list(u, "restored").len(),
                list(u, "movedAside").len(),
                s(u, "asideFolder")
            ))
            .tone(Tone::Ok),
        ],
        "partly" => vec![
            Row::gap(),
            Row::text(&format!(
                "Undone, partly: {} could not be put back.",
                list(u, "failed").len()
            ))
            .tone(Tone::Warn),
        ],
        _ => vec![Row::gap(), Row::text(s(u, "error")).tone(Tone::Error)],
    }
}

/// A step that counts: the footer draws a bar beside its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// the status line it stands for
    said: String,
    /// the line without its count
    pub words: String,
    pub percent: u8,
}

fn step_of(line: &Value) -> Option<Step> {
    let of = n(line, "of");
    if s(line, "kind") == "note" || of == 0 {
        return None;
    }
    let words = format!("{} {}", s(line, "step"), s(line, "item"));
    Some(Step {
        said: progress_words(line),
        words: words.trim_end().to_string(),
        percent: (n(line, "done").saturating_mul(100) / of).min(100) as u8,
    })
}

/// A progress line as the status line says it.
pub fn progress_words(line: &Value) -> String {
    match s(line, "kind") {
        "note" => s(line, "text").to_string(),
        _ => {
            let item = s(line, "item");
            let item = if item.is_empty() {
                String::new()
            } else {
                format!(" {item}")
            };
            format!(
                "{}{item}: {} of {}",
                s(line, "step"),
                n(line, "done"),
                n(line, "of")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::env::{Env, Table};
    use crate::maint::out::Collect;
    use crate::maint::run::Fake;
    use crate::maint::scratch;
    use crate::maint::setup::export::{Mode, Stamp};
    use std::fs;

    fn args(page: Page, source: Option<&str>) -> Args {
        Args {
            page: Some(page.into()),
            source: source.map(PathBuf::from),
            maps: Vec::new(),
            map_error: None,
            root: None,
        }
    }

    fn state(name: &str, a: &Args) -> (State, PathBuf) {
        let d = scratch("pages", name);
        let setup = d.join("setup");
        fs::create_dir_all(&setup).unwrap();
        (
            State::new(a, &setup, "default folder", None, "2026-12-12"),
            d,
        )
    }

    fn jobs(fx: &[Effect]) -> Vec<&Job> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::Job(j) => Some(j),
                _ => None,
            })
            .collect()
    }

    /// The real plan of a tiny setup folder, made over `blockers`.
    fn real_plan(name: &str, blockers: Vec<(&'static str, u32)>) -> (Value, PathBuf) {
        let d = scratch("pages", name);
        let src = d.join("src");
        let put = |rel: &str, text: &str| {
            let p = src.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        put(
            "manifest.json",
            r#"{"format":1,"home":"C:\\old","projects":{"C--old-proj":"C:\\old\\proj"}}"#,
        );
        put("claude/CLAUDE.md", "# memory\n");
        put("claude/skills/a/SKILL.md", "skill\n");
        put("claude/projects/C--old-proj/memory/MEMORY.md", "m\n");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let opts = import::Options {
            src: src.clone(),
            maps: Vec::new(),
            pick: None,
            root_by: "default folder".into(),
        };
        let mut c = Collect::default();
        import::import(
            &env,
            &Fake::new(&[]),
            &Table(blockers),
            &Stamp {
                made: "2026-12-12T10:00:00Z".into(),
                unix: 1,
                machine: "PC".into(),
            },
            &opts,
            &|| None,
            &crate::maint::setup::apply::kit::kit().gear(),
            Mode::Plan,
            &mut c,
        );
        (c.outcome().unwrap().clone(), src)
    }

    fn event(tag: Tag, line: Value) -> Event {
        Event { tag, line }
    }

    /// A row's sign as `(mark, tone, the words it stands for, what follows)`.
    fn sign(r: &Row) -> (&str, Tone, &str, &str) {
        let s = r.sign.as_ref().unwrap_or_else(|| panic!("no sign: {r:?}"));
        (s.mark, s.tone, s.tip.as_str(), s.after.as_str())
    }

    fn texts(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| r.text.clone()).collect()
    }

    fn row<'a>(rows: &'a [Row], id: &str) -> &'a Row {
        rows.iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no row {id}: {:?}", texts(rows)))
    }

    /// The icon button `id`, whichever row it is on.
    fn act<'a>(rows: &'a [Row], id: &str) -> Option<&'a Act> {
        rows.iter().flat_map(|r| &r.acts).find(|a| a.id == id)
    }

    /// The dropdown's or checklist's choice `id`, whichever row it is in.
    fn choice<'a>(rows: &'a [Row], id: &str) -> Option<&'a Choice> {
        rows.iter().flat_map(|r| &r.choices).find(|c| c.id == id)
    }

    /// Export and Import are one page: the two halves, each under its part's
    /// title, whichever word the window came by.
    #[test]
    fn export_and_import_are_one_page_of_two_parts() {
        let (mut st, _) = state("merged", &args(Page::Export, None));
        let rows = st.rows();
        let parts: Vec<_> = rows
            .iter()
            .filter(|r| r.kind == Kind::Part)
            .map(|r| (r.id.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(parts, [("part-export", "Export"), (IMPORT_PART, "Import")]);
        assert_eq!(rows[0].id, "part-export");
        let at = |id: &str| rows.iter().position(|r| r.id == id).unwrap();
        assert!(at("history") < at("export-save") && at("export-save") < at(IMPORT_PART));
        assert!(at(IMPORT_PART) < at("choose-zip"));
        // the parts' titles stand for the old page titles
        assert!(
            rows.iter()
                .all(|r| r.text != "Export setup" && r.text != "Import setup")
        );
        assert!(has_text(&rows, ZIP_LINE) && has_text(&rows, TRUST_LINE));
        let folder = &row(&rows, "choose-zip").acts[0];
        assert_eq!((folder.id.as_str(), folder.icon), ("choose-dir", "folder"));
        assert!(matches!(
            st.press("choose-dir").as_slice(),
            [Effect::Dialog(Dialog::OpenFolder)]
        ));
        st.page = Page::Import;
        assert_eq!(st.rows(), rows);
        // a write greys the icon as it does its row's button
        st.writing = true;
        let rows = st.rows();
        assert!(!row(&rows, "choose-zip").enabled);
        assert!(!act(&rows, "choose-dir").unwrap().enabled);
        assert!(st.press("choose-dir").is_empty());
    }

    #[test]
    fn the_privacy_checklist_says_all_none_or_how_many() {
        let (mut st, _) = state("privacy-list", &args(Page::Export, None));
        st.export.privacy.clear();
        let of = privacy::CATALOG.len();
        let list = row(&st.rows(), "privacy").clone();
        assert!(list.kind == Kind::Choice && list.multi && list.acts.is_empty());
        assert_eq!((list.shown(), list.choices.len()), ("None", of));
        for (c, item) in list.choices.iter().zip(privacy::CATALOG) {
            assert_eq!(c.id, format!("priv:{}", item.id));
            assert_eq!(c.tip, format!("{} ({})", item.words, item.scope.word()));
        }
        st.export
            .privacy
            .extend(privacy::CATALOG.iter().map(|i| i.id.to_string()));
        assert_eq!(row(&st.rows(), "privacy").shown(), "All");
        st.tick("priv:location", false);
        assert_eq!(
            row(&st.rows(), "privacy").shown(),
            format!("{} of {of}", of - 1)
        );
    }

    #[test]
    fn the_plan_fills_the_import_page() {
        let (plan, src) = real_plan("fills", vec![]);
        let (mut st, _) = state("fills-state", &args(Page::Import, src.to_str()));
        let fx = st.start();
        // the export's plan is slow, so what was asked for does not wait for it
        let tags: Vec<Tag> = jobs(&fx).iter().map(|j| j.tag()).collect();
        assert_eq!(
            tags,
            [Tag::ImportPlan, Tag::Earlier, Tag::Tools, Tag::ExportPlan]
        );
        st.page = Page::Import;
        st.on_event(&event(Tag::ImportPlan, plan.clone()));
        let rows = st.rows();
        let all = texts(&rows).join("\n");
        assert!(all.contains(TRUST_LINE), "{all}");
        assert!(all.contains("Source: "), "{all}");
        assert!(all.contains("Ready."), "{all}");
        // a folder has no checksum to compare
        assert!(all.contains("A folder: it has no checksum."), "{all}");
        // a tick per file group, each ticked, with its files counted
        let skills = row(&rows, "pick:claude/skills");
        assert!(skills.on && skills.text.contains("1 file"), "{skills:?}");
        assert!(row(&rows, "pick:claude/CLAUDE.md").on);
        assert!(row(&rows, "pick:claude/projects/C--old-proj").on);
        // the project whose folder is not here, with a maps-to field
        let map = row(&rows, r"map:C:\old\proj");
        assert_eq!(map.kind, Kind::Field);
        // the old folder, then the arrow that says "maps to", then the box
        assert_eq!(map.text, r"C:\old\proj");
        assert_eq!(sign(map), ("arrow", Tone::Dim, "maps to", ""));
        assert!(all.contains("Projects whose folder is not here"), "{all}");
        // Import is on, and writes
        let imp = row(&rows, "import");
        assert!(imp.enabled && imp.write, "{imp:?}");
        // the picks the plan holds are the ids --pick takes
        let mut ids = picked_ids(&plan);
        ids.sort();
        assert!(ids.contains(&"claude/skills".to_string()), "{ids:?}");
    }

    #[test]
    fn import_button_waits_for_ready() {
        // VS Code and two Claude Code processes run: the lines say who, and
        // the button is off
        let (blocked, src) = real_plan(
            "blocked",
            vec![
                ("Code", 11),
                ("Code", 12),
                ("Code", 13),
                ("claude", 21),
                ("claude", 22),
            ],
        );
        let (mut st, _) = state("blocked-state", &args(Page::Import, src.to_str()));
        st.start();
        st.on_event(&event(Tag::ImportPlan, blocked));
        let rows = st.rows();
        let all = texts(&rows).join("\n");
        assert!(
            all.contains("VS Code is running (3 processes): close it to import."),
            "{all}"
        );
        assert!(
            all.contains("Claude Code is running (2 processes): end those chats to import."),
            "{all}"
        );
        assert!(!row(&rows, "import").enabled);
        assert!(act(&rows, "again").unwrap().enabled, "Check again stays on");
        assert!(
            st.press("import").is_empty(),
            "a press on a greyed button asks nothing"
        );

        // Check again plans again; this time nothing runs
        let fx = st.press("again");
        assert!(matches!(jobs(&fx)[0], Job::ImportPlan(_)));
        let (ready_plan, _) = real_plan("blocked-ready", vec![]);
        st.on_event(&event(Tag::ImportPlan, ready_plan.clone()));
        assert!(row(&st.rows(), "import").enabled);

        // the click carries the plan's id and the options it was planned with
        let fx = st.press("import");
        match jobs(&fx)[0] {
            Job::ImportRun { opts, plan_id } => {
                assert_eq!(plan_id, ready_plan["planId"].as_str().unwrap());
                assert_eq!(opts.src, st.import.src.clone().unwrap());
            }
            other => panic!("{other:?}"),
        }
        // while it runs every writing button is grey, on every page
        assert!(st.writing);
        let rows = st.rows();
        assert!(rows.iter().filter(|r| r.write).all(|r| !r.enabled));
        assert!(!act(&rows, "again").unwrap().enabled);
        assert!(!act(&rows, "choose-dir").unwrap().enabled);
        st.page = Page::Export;
        let rows = st.rows();
        assert!(rows.iter().filter(|r| r.write).all(|r| !r.enabled));
        assert!(!rows.iter().find(|r| r.id == "export-save").unwrap().enabled);

        // a plan the folder changed under is planned again, never written
        st.on_event(&event(Tag::ImportRun, crate::maint::out::changed()));
        assert!(!st.writing);

        // nothing ticked, nothing to import
        let mut p = ready_plan;
        for g in p["groups"].as_array_mut().unwrap() {
            g["pick"] = json!(false);
        }
        for k in p["installs"].as_array_mut().unwrap() {
            k["pick"] = json!(false);
        }
        st.page = Page::Import;
        st.on_event(&event(Tag::ImportPlan, p));
        assert!(!st.import_enabled());
    }

    #[test]
    fn the_import_page_says_above_the_tools_that_some_installers_ask_windows() {
        let (mut p, src) = real_plan("installers-ask", vec![]);
        p["installs"] = json!([{"id": "w:Git.Git", "kind": "winget", "what": "Git.Git",
            "command": "winget install -e --id Git.Git", "state": "unchecked", "pick": true}]);
        let (mut st, _) = state("installers-ask-state", &args(Page::Import, src.to_str()));
        st.start();
        st.on_event(&event(Tag::ImportPlan, p.clone()));
        assert!(!has_text(
            &st.rows(),
            crate::maint::setup::plan::INSTALLERS_ASK
        ));
        p["installersAsk"] = json!(crate::maint::setup::plan::INSTALLERS_ASK);
        st.on_event(&event(Tag::ImportPlan, p));
        let rows = st.rows();
        let at = |t: &str| rows.iter().position(|r| r.text == t).unwrap();
        // the line is right under the checklist of the tools
        assert_eq!(
            rows.iter().position(|r| r.id == "installs").unwrap() + 1,
            at(crate::maint::setup::plan::INSTALLERS_ASK)
        );
        assert!(choice(&rows, "pick:w:Git.Git").unwrap().on);
    }

    /// The plan's tools and privacy items are checklists as Export's are: one
    /// that will not be done says why, cannot be ticked and is not counted.
    #[test]
    fn the_plans_tools_and_privacy_items_are_checklists() {
        let (mut p, src) = real_plan("import-lists", vec![]);
        p["installs"] = json!([
            {"id": "w:Git.Git", "kind": "winget", "what": "Git.Git",
             "command": "winget install -e --id Git.Git", "pick": true},
            {"id": "x:ruff", "kind": "pipx", "what": "ruff", "command": "pipx install ruff",
             "skip": "pipx is not here", "pick": true},
        ]);
        p["privacy"] = json!([{"id": "p:location", "text": "Location off", "state": "differs",
            "pick": false}]);
        let (mut st, _) = state("import-lists-state", &args(Page::Import, src.to_str()));
        st.start();
        st.on_event(&event(Tag::ImportPlan, p));
        let rows = st.rows();
        let tools = row(&rows, "installs");
        assert!(tools.kind == Kind::Choice && tools.multi, "{tools:?}");
        assert_eq!((tools.shown(), tools.choices.len()), ("All", 2));
        let ruff = choice(&rows, "pick:x:ruff").unwrap();
        assert!(ruff.off && !ruff.on, "{ruff:?}");
        assert!(ruff.text.ends_with("not done: pipx is not here"));
        let items = row(&rows, "import-privacy");
        assert_eq!(items.shown(), "None");
        let words = &items.choices[0].text;
        assert_eq!(items.choices[0].tip, format!("{words} (here now: differs)"));
        // a tick in either is asked of the plan by its id
        let fx = st.tick("pick:p:location", true);
        match jobs(&fx)[0] {
            Job::ImportPlan(o) => {
                let pick = o.pick.clone().unwrap();
                assert!(pick.contains(&"p:location".to_string()), "{pick:?}");
            }
            other => panic!("{other:?}"),
        }
    }

    /// The two long lists of Import are one line each with its count, opened
    /// and closed by a press; opening one asks for nothing.
    #[test]
    fn the_long_lists_of_import_are_folded_until_asked_for() {
        let (mut p, src) = real_plan("folds", vec![]);
        for f in p["files"].as_array_mut().unwrap() {
            f["action"] = json!("replace");
            f["here"] = json!({"bytes": 1, "modified": "2026-12-01T00:00:00Z"});
            f["zip"] = json!({"bytes": 2, "modified": "2026-12-02T00:00:00Z"});
        }
        let count = p["files"].as_array().unwrap().len();
        let (mut st, _) = state("folds-state", &args(Page::Import, src.to_str()));
        st.start();
        st.on_event(&event(Tag::ImportPlan, p));
        let rows = st.rows();
        let fold = row(&rows, REPLACED);
        assert_eq!((fold.kind, fold.on), (Kind::Fold, false));
        assert_eq!(fold.detail, count.to_string());
        let replaces = |st: &State| {
            st.rows()
                .iter()
                .filter(|r| r.text.starts_with("replace  "))
                .count()
        };
        assert_eq!(replaces(&st), 0);
        assert!(st.press(REPLACED).is_empty());
        assert!(row(&st.rows(), REPLACED).on);
        assert_eq!(replaces(&st), count);
        assert!(st.press(REPLACED).is_empty());
        assert_eq!(replaces(&st), 0);
        // nothing imported here yet: a line and nothing to open
        assert!(has_text(&st.rows(), "No earlier imports."));
        assert!(st.rows().iter().all(|r| r.id != EARLIER));
    }

    /// What a footer button brings is named for the window to scroll to: the
    /// plan's page stays where it is, a result does not.
    #[test]
    fn a_result_is_named_for_the_window_to_bring_on_view() {
        let (mut st, _) = state("look", &args(Page::Export, None));
        st.start();
        assert_eq!(st.look, None);
        st.on_event(&event(
            Tag::ExportRun,
            json!({"outcome": "exported", "zip": r"C:\x.zip", "sha256": "ab", "bytes": 1,
                   "files": 1, "leftOut": [], "stripped": []}),
        ));
        let at = st.look.expect("a result is looked at");
        assert!(st.rows().iter().any(|r| r.id == at), "{at}");
    }

    #[test]
    fn an_ask_with_a_source_plans_it_unless_a_write_runs() {
        let (mut st, _) = state("ask", &args(Page::Export, None));
        // the page's own reads are asked for already
        st.start();
        let ask = |page: Page, src: Option<&str>| Ask {
            page: Some(page.into()),
            source: src.map(PathBuf::from),
            at: "2026-12-12T10:00:00.000Z".into(),
        };
        // a source on the Import part is planned as the command line would
        let fx = st.on_ask(&ask(Page::Import, Some(r"C:\x\setup")));
        assert_eq!(st.page, Page::Import);
        match jobs(&fx).as_slice() {
            [Job::ImportPlan(o)] => {
                assert_eq!(o.src, PathBuf::from(r"C:\x\setup"));
                assert_eq!(o.root_by, "default folder");
            }
            other => panic!("{other:?}"),
        }
        // no source: the page switches and nothing is planned
        assert!(st.on_ask(&ask(Page::Export, None)).is_empty());
        assert_eq!(st.page, Page::Export);
        assert!(st.on_ask(&ask(Page::Import, None)).is_empty());
        // the Setup page asks for its project list and its first section
        let fx = st.on_ask(&ask(Page::Setup, None));
        assert_eq!(st.page, Page::Setup);
        assert!(matches!(
            jobs(&fx).as_slice(),
            [Job::SetupProjects, Job::SetupView(_)]
        ));
        assert!(st.on_ask(&ask(Page::Export, None)).is_empty());
        // a source on another page is not planned
        assert!(st.on_ask(&ask(Page::Export, Some(r"C:\y"))).is_empty());
        // a write runs: the page switches, the source waits for the user
        st.writing = true;
        let before = st.import.src.clone();
        assert!(st.on_ask(&ask(Page::Import, Some(r"C:\z"))).is_empty());
        assert_eq!(st.page, Page::Import);
        assert_eq!(st.import.src, before, "the running import's source stays");
        // no page: the window comes forward and keeps its page
        let none = Ask {
            page: None,
            source: None,
            at: "2026-12-12T10:00:01.000Z".into(),
        };
        assert!(st.on_ask(&none).is_empty());
        assert_eq!(st.page, Page::Import);
        // a group's head shows its first page
        let head = Ask {
            page: Some(PageId::Maintenance),
            ..none
        };
        st.on_ask(&head);
        assert_eq!(st.page, Page::Export);
    }

    #[test]
    fn the_command_line_fills_the_page_and_its_maps_the_fields() {
        let mut a = args(Page::Import, Some(r"C:\x\setup"));
        a.maps = vec![(r"C:\old\proj".into(), r"D:\here".into())];
        let (mut st, _) = state("cli", &a);
        let fx = st.start();
        match jobs(&fx).iter().find(|j| j.tag() == Tag::ImportPlan) {
            Some(Job::ImportPlan(o)) => {
                assert_eq!(
                    o.maps,
                    [(r"C:\old\proj".to_string(), r"D:\here".to_string())]
                );
            }
            other => panic!("{other:?}"),
        }
        // a map the plan has no project for is still a field
        let (plan, _) = real_plan("cli-plan", vec![]);
        st.on_event(&event(Tag::ImportPlan, plan));
        st.page = Page::Import;
        let rows = st.rows();
        let f = row(&rows, r"map:C:\old\proj");
        assert_eq!(f.value, r"D:\here");
        // typing in the field changes the maps and asks for a new plan
        st.edit(r"map:C:\old\proj", r"D:\there");
        assert_eq!(st.import.maps[0].1, r"D:\there");
        assert!(st.import.dirty);
        assert!(
            !st.import_enabled(),
            "a plan not made again is not the one shown"
        );
        let fx = st.accept(r"map:C:\old\proj", r"D:\there");
        assert!(matches!(jobs(&fx)[0], Job::ImportPlan(o) if o.maps[0].1 == r"D:\there"));
        assert!(!st.import.dirty);
        // an emptied field is no map
        st.edit(r"map:C:\old\proj", "  ");
        assert!(st.import.maps.is_empty());
    }

    #[test]
    fn a_tick_of_the_plan_is_asked_for_by_its_id() {
        let (plan, src) = real_plan("ticks", vec![]);
        let (mut st, _) = state("ticks-state", &args(Page::Import, src.to_str()));
        st.start();
        st.on_event(&event(Tag::ImportPlan, plan.clone()));
        let fx = st.tick("pick:claude/skills", false);
        match jobs(&fx)[0] {
            Job::ImportPlan(o) => {
                let pick = o.pick.clone().unwrap();
                assert!(!pick.contains(&"claude/skills".to_string()), "{pick:?}");
                assert!(pick.contains(&"claude/CLAUDE.md".to_string()), "{pick:?}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_export_page_carries_its_ticks_to_the_choices_and_the_save_to_the_run() {
        let (mut st, d) = state("export", &args(Page::Export, None));
        let fx = st.start();
        assert_eq!(
            jobs(&fx).iter().map(|j| j.tag()).collect::<Vec<_>>(),
            [Tag::Earlier, Tag::Tools, Tag::ExportPlan]
        );
        // the tools are one checklist, looked for until winget's list comes
        let rows = st.rows();
        let list = row(&rows, "tools");
        assert_eq!((list.shown(), list.enabled), ("Looking...", false));
        // the tool list from winget adds unticked rows
        st.on_event(&event(
            Tag::Tools,
            json!({"outcome": "tools", "list": [{"id": "Git.Git", "source": "winget"}, {"id": "Microsoft.PowerShell", "source": "winget"}]}),
        ));
        let rows = st.rows();
        let list = row(&rows, "tools");
        assert!(list.kind == Kind::Choice && list.multi && list.enabled);
        assert_eq!((list.shown(), list.choices.len()), ("None", 2));
        assert!(!rows.iter().any(|r| r.id.starts_with("tool-args:")));
        let fx = st.tick("tool:Microsoft.PowerShell", true);
        // a ticked one, and no other, has a box for its install options, and
        // what is typed there, by the box's own id, is kept
        let rows = st.rows();
        assert_eq!(row(&rows, "tools").shown(), "1 of 2");
        let args: Vec<_> = rows
            .iter()
            .filter(|r| r.id.starts_with("tool-args:"))
            .collect();
        assert_eq!(args.len(), 1);
        assert_eq!(args[0].kind, Kind::Field);
        assert_eq!(args[0].text, "Microsoft.PowerShell");
        // the tools and the notes are written before the plan reads them
        let tags: Vec<Tag> = jobs(&fx).iter().map(|j| j.tag()).collect();
        assert_eq!(tags, [Tag::Choose, Tag::Choose, Tag::ExportPlan]);
        st.edit(&args[0].id, r#"--location "C:\pwsh 7""#);
        assert_eq!(
            row(&st.rows(), &args[0].id).value,
            r#"--location "C:\pwsh 7""#
        );
        let tools: Value = serde_json::from_str(&st.tools_json()).unwrap();
        assert_eq!(
            tools,
            json!([{"id": "Microsoft.PowerShell", "source": "winget", "args": ["--location", r"C:\pwsh 7"]}])
        );
        // a catalog item's tick is the choice, and Take this PC's values reads back
        let fx = st.tick("priv:location", true);
        assert!(matches!(jobs(&fx)[0], Job::Choose(ChooseOp::Item(i, true)) if i == "location"));
        st.on_event(&event(
            Tag::Choose,
            json!({"outcome": "changed", "privacy": ["location", "feedback-prompts"], "updatePolicy": false}),
        ));
        assert!(st.export.privacy.contains("feedback-prompts"));
        let rows = st.rows();
        assert!(choice(&rows, "priv:feedback-prompts").unwrap().on);
        assert!(!choice(&rows, "priv:search-cloud").unwrap().on);

        // Export... is off until a plan is shown, then asks for the Save dialog
        assert!(!row(&rows, "export-save").enabled);
        assert!(st.press("export-save").is_empty());
        st.on_event(&event(
            Tag::ExportPlan,
            json!({"outcome": "plan", "planId": "p", "groups": [{"id": "claude/skills", "files": 2, "bytes": 2048}], "files": 2, "bytes": 2048,
                   "leftOut": [{"path": "claude/x.txt", "why": "holds a key", "flagged": true}, {"path": "claude/data", "why": "runtime", "bytes": 5}],
                   "stripped": [{"path": "settings.json", "what": "env.TOKEN"}], "notes": ["a note"]}),
        ));
        let rows = st.rows();
        let all = texts(&rows).join("\n");
        assert!(all.contains("2 files in all, 2.0 KB"), "{all}");
        assert!(all.contains("Taken out of files"), "{all}");
        // the flagged file has an Include anyway tick, off
        let inc = row(&rows, "inc:claude/x.txt");
        assert!(!inc.on && inc.detail == "Include anyway", "{inc:?}");
        assert!(row(&rows, "export-save").enabled);
        assert!(all.contains(ZIP_LINE));
        let fx = st.press("export-save");
        assert!(matches!(fx[0], Effect::Dialog(Dialog::SaveZip)));
        // the zip's name comes from the dialog: the run carries the shown size
        let fx = st.dialog_done(Dialog::SaveZip, Some(d.join("x.zip")));
        match jobs(&fx).last().unwrap() {
            Job::ExportRun { opts, shown } => {
                assert_eq!(*shown, (2, 2048));
                assert_eq!(opts.out, d.join("x.zip"));
            }
            other => panic!("{other:?}"),
        }
        assert!(st.writing);
        // a cancelled dialog does nothing
        assert!(st.dialog_done(Dialog::SaveZip, None).is_empty());
        // the answer: the zip, its checksum, to compare on the other PC
        st.on_event(&event(
            Tag::ExportRun,
            json!({"outcome": "exported", "zip": r"C:\x.zip", "sha256": "ab".repeat(32), "bytes": 4096, "files": 3, "leftOut": [{}], "stripped": []}),
        ));
        assert!(!st.writing);
        let all = texts(&st.rows()).join("\n");
        assert!(
            all.contains(&format!("SHA-256: {}", "ab".repeat(32))),
            "{all}"
        );
        assert!(all.contains(r"Saved C:\x.zip"), "{all}");
    }

    #[test]
    fn an_undo_is_planned_first_and_waits_for_ready() {
        let (mut st, _) = state("undo", &args(Page::Import, None));
        st.page = Page::Import;
        st.on_event(&event(
            Tag::Earlier,
            json!({"outcome": "earlier", "list": [
                {"name": "import-20261211-101500", "made": "2026-12-11T10:15:00Z", "source": "S.zip", "undone": false},
                {"name": "import-20261210-090000", "made": "2026-12-10T09:00:00Z", "source": "T.zip", "undone": true}]}),
        ));
        assert_eq!(row(&st.rows(), EARLIER).detail, "2");
        assert!(act(&st.rows(), "undo:import-20261211-101500").is_none());
        st.press(EARLIER);
        let rows = st.rows();
        let all = texts(&rows).join("\n");
        assert!(
            all.contains("2026-12-11 10:15  S.zip  can be undone"),
            "{all}"
        );
        assert!(all.contains("2026-12-10 09:00  T.zip  undone"), "{all}");
        // only the one not undone has Undo...
        let undo = act(&rows, "undo:import-20261211-101500").expect("the icon");
        assert_eq!((undo.icon, undo.tip.as_str()), ("undo", "Undo..."));
        assert!(act(&rows, "undo:import-20261210-090000").is_none());
        let fx = st.press("undo:import-20261211-101500");
        assert!(matches!(jobs(&fx)[0], Job::UndoPlan(id) if id == "import-20261211-101500"));
        // VS Code runs: the plan is shown, its button is off
        st.on_event(&event(
            Tag::UndoPlan,
            json!({"outcome": "plan", "op": "undo", "planId": "u1", "import": "import-20261211-101500",
                   "blockers": [{"what": "Code", "pids": [5]}],
                   "files": [{"target": "a", "action": "put back", "changedSince": true}, {"target": "b", "action": "move aside", "changedSince": false}]}),
        ));
        let rows = st.rows();
        let all = texts(&rows).join("\n");
        assert!(
            all.contains("VS Code is running (1 process): close it to undo."),
            "{all}"
        );
        assert!(
            all.contains("1 file put back, 1 file moved aside."),
            "{all}"
        );
        assert!(!row(&rows, "undo-run").enabled);
        let cancel = &row(&rows, "undo-run").acts[0];
        assert_eq!((cancel.id.as_str(), cancel.icon), ("undo-cancel", "close"));
        assert!(cancel.enabled);
        assert!(st.press("undo-run").is_empty());
        // ready: it runs with the plan's id
        st.on_event(&event(
            Tag::UndoPlan,
            json!({"outcome": "plan", "op": "undo", "planId": "u2", "import": "import-20261211-101500", "blockers": [], "files": []}),
        ));
        let fx = st.press("undo-run");
        assert!(matches!(jobs(&fx)[0], Job::UndoRun { id, plan_id }
            if id == "import-20261211-101500" && plan_id == "u2"));
        assert!(st.writing);
        let fx = st.on_event(&event(
            Tag::UndoRun,
            json!({"outcome": "undone", "import": "x", "restored": ["a"], "movedAside": [], "asideFolder": "F"}),
        ));
        assert!(!st.writing && st.import.undo.is_none());
        assert!(matches!(jobs(&fx)[0], Job::Earlier));
    }

    #[test]
    fn state_lines_say_who_runs_and_what_to_do() {
        let b = |what: &str, n: u32| json!({"what": what, "pids": (0..n).collect::<Vec<_>>()});
        assert_eq!(state_line(&[], "import"), ("Ready.".to_string(), true));
        assert_eq!(
            state_line(&[b("Code", 3)], "import"),
            (
                "VS Code is running (3 processes): close it to import.".to_string(),
                false
            )
        );
        assert_eq!(
            state_line(&[b("claude", 2)], "import").0,
            "Claude Code is running (2 processes): end those chats to import."
        );
        assert_eq!(
            state_line(&[b("Code", 1), b("claude", 1)], "undo").0,
            "VS Code is running (1 process): close it to undo. Claude Code is running (1 process): end those chats to undo."
        );
    }

    #[test]
    fn install_options_split_and_join_with_quotes() {
        assert_eq!(
            split_args(r#"--location C:\pwsh7"#),
            ["--location", r"C:\pwsh7"]
        );
        assert_eq!(
            split_args(r#"  --location "C:\a b"  -x "#),
            ["--location", r"C:\a b", "-x"]
        );
        assert!(split_args("   ").is_empty());
        assert_eq!(
            join_args(&["--location".into(), r"C:\a b".into()]),
            r#"--location "C:\a b""#
        );
        assert_eq!(
            split_args(&join_args(&["a b".into(), "c".into()])),
            ["a b", "c"]
        );
    }

    #[test]
    fn sizes_and_times_are_said_in_words() {
        assert_eq!(size_words(312), "312 B");
        assert_eq!(size_words(11_469), "11.2 KB");
        assert_eq!(size_words(4 * 1024 * 1024), "4.0 MB");
        assert_eq!(when_words("2026-12-11T10:15:00Z"), "2026-12-11 10:15");
        assert_eq!(when_words(""), "");
        assert_eq!(when_words("soon"), "soon");
    }

    /// The words are the Settings window's page table's (settings/pages.rs),
    /// which tests the table itself.
    #[test]
    fn a_page_reads_its_word_from_the_one_table() {
        assert_eq!(Page::default(), Page::Export, "the first page opens");
        assert_eq!(Page::parse("setup"), Some(Page::Setup));
        assert_eq!(Page::parse("IMPORT"), Some(Page::Import));
        assert_eq!(Page::parse("nonsense"), None);
    }

    // ---- the History page ---------------------------------------------------

    fn pick<'a>(rows: &'a [Row], id: &str) -> Option<&'a Row> {
        rows.iter().find(|r| r.id == id)
    }

    fn has_text(rows: &[Row], text: &str) -> bool {
        rows.iter().any(|r| r.text.contains(text))
    }

    /// A State on the History page with no sync roots of this PC.
    fn history_state(name: &str) -> State {
        let (mut st, _) = state(name, &args(Page::History, None));
        st.history.sync_roots = Vec::new();
        st
    }

    fn listed(chats: Value) -> Event {
        event(
            Tag::HistoryList,
            json!({"outcome": "listed", "dir": r"E:\Backups\chats", "daily": true,
                   "fileHistory": false, "lastPass": "2026-12-11T11:00:00Z",
                   "chats": chats, "kept": [],
                   "last": {"at": "2026-12-11T11:00:00Z", "dir": r"E:\Backups\chats",
                            "outcome": "backedUp", "copied": 3, "bytes": 2048}}),
        )
    }

    fn three_chats() -> Value {
        json!([
            {"provider": "claude", "id": "old", "key": "c---app", "cwd": r"c:\_Workspace\app",
             "title": "Old one", "bytes": 100, "modified": "2026-12-01T10:00:00Z", "state": "in Claude"},
            {"provider": "claude", "id": "lost", "key": "c---app", "cwd": r"c:\_Workspace\app",
             "title": "Lost one", "bytes": 4096, "modified": "2026-12-10T10:00:00Z",
             "state": "only in the backup"},
            {"provider": "claude", "id": "cut", "key": "c---web", "cwd": null,
             "title": null, "bytes": 5120, "modified": "2026-12-11T10:00:00Z",
             "state": "shorter in Claude"},
        ])
    }

    #[test]
    fn a_synced_folder_gets_the_warning() {
        let roots = vec![r"C:\Users\u\OneDrive".to_string()];
        for p in [
            r"C:\Users\u\OneDrive\chats",
            r"c:\users\U\onedrive",
            "C:/Users/u/OneDrive/a/b",
            r"D:\Dropbox\backups",
            r"G:\My Drive\chats",
            r"E:\Google Drive\x",
        ] {
            assert!(history::synced(p, &roots), "{p}");
        }
        for p in [
            r"E:\Backups\chats",
            r"C:\Users\u\OneDrive-old\chats",
            r"C:\Users\u",
            r"C:\Users\u\Documents\Dropboxes",
        ] {
            assert!(!history::synced(p, &roots), "{p}");
        }
        assert!(!history::synced(r"C:\Users\u\OneDrive", &[]));

        // on the page: the default folder has none, a synced pick has it in
        // the warning colour and the pick still stands
        let mut st = history_state("hist-synced");
        st.history.sync_roots = roots;
        assert!(!has_text(&st.rows(), history::SYNCED_LINE));
        st.on_event(&event(
            Tag::HistorySet,
            json!({"outcome": "changed", "dir": r"C:\Users\u\OneDrive\chats",
                   "daily": false, "fileHistory": false}),
        ));
        let rows = st.rows();
        let warn = rows
            .iter()
            .find(|r| r.text == history::SYNCED_LINE)
            .expect("the warning");
        assert_eq!(warn.tone, Tone::Warn);
        // the folder alone, after its mark, whose tooltip is the word
        let folder = rows
            .iter()
            .find(|r| r.text == r"C:\Users\u\OneDrive\chats")
            .expect("the folder");
        assert_eq!((folder.icon, folder.icon_tip), ("folder", "Folder"));
        // the words beside the folder are there either way
        assert_eq!(folder.tip, history::FOLDER_LINE);
        // back on a folder that is not synced, no warning
        st.on_event(&event(
            Tag::HistorySet,
            json!({"outcome": "changed", "dir": r"E:\Backups\chats",
                   "daily": false, "fileHistory": false}),
        ));
        assert!(!has_text(&st.rows(), history::SYNCED_LINE));
    }

    /// Export's plan reads all it would hold, so a window opened on another
    /// page does not ask for it, and that page does not wait for it.
    #[test]
    fn the_export_page_asks_for_its_reads_once_when_first_shown() {
        let reads = [Tag::Earlier, Tag::Tools, Tag::ExportPlan];
        let tags = |fx: &[Effect]| jobs(fx).iter().map(|j| j.tag()).collect::<Vec<_>>();
        for (name, to) in [("exp-lazy", Page::Export), ("imp-lazy", Page::Import)] {
            let (mut st, _) = state(name, &args(Page::Check, None));
            assert_eq!(tags(&st.start()), [Tag::CheckRun]);
            assert_eq!(tags(&st.go(to)), reads);
            assert!(st.go(Page::Check).is_empty());
            assert!(st.go(Page::Export).is_empty(), "asked once");
            assert!(st.go(Page::Import).is_empty(), "one page");
        }
        // the line under the page stays a running write's
        let (mut st, _) = state("exp-lazy-write", &args(Page::History, None));
        st.start();
        st.writing = true;
        st.status = "Backing up your chats...".into();
        assert_eq!(tags(&st.go(Page::Export)), reads);
        assert_eq!(st.status, "Backing up your chats...");
        // an ask with a source plans the import once, before the slow reads
        let (mut st, _) = state("exp-lazy-ask", &args(Page::Check, None));
        st.start();
        let ask = Ask {
            page: Some(PageId::Import),
            source: Some(PathBuf::from(r"C:\x\setup")),
            at: "2026-12-25T10:00:00.000Z".into(),
        };
        let all = [Tag::ImportPlan, Tag::Earlier, Tag::Tools, Tag::ExportPlan];
        assert_eq!(tags(&st.on_ask(&ask)), all);
        assert_eq!(tags(&st.on_ask(&ask)), [Tag::ImportPlan]);
    }

    #[test]
    fn the_history_page_asks_for_its_list_once_when_first_shown() {
        // the window opens on Export: no read of the folder
        let (mut st, _) = state("hist-lazy", &args(Page::Export, None));
        assert!(
            !jobs(&st.start())
                .iter()
                .any(|j| matches!(j, Job::HistoryList))
        );
        let fx = st.go(Page::History);
        assert!(matches!(jobs(&fx).as_slice(), [Job::HistoryList]));
        assert!(st.go(Page::Export).is_empty());
        assert!(st.go(Page::History).is_empty(), "asked once");
        // the window opened on History, or asked to come to it
        let mut st = history_state("hist-lazy-open");
        assert!(
            jobs(&st.start())
                .iter()
                .any(|j| matches!(j, Job::HistoryList))
        );
        let (mut st, _) = state("hist-lazy-ask", &args(Page::Export, None));
        st.start();
        let ask = Ask {
            page: Some(PageId::History),
            source: None,
            at: "2026-12-12T10:00:00.000Z".into(),
        };
        assert!(matches!(
            jobs(&st.on_ask(&ask)).as_slice(),
            [Job::HistoryList]
        ));
        assert_eq!(st.page, Page::History);
    }

    #[test]
    fn the_list_shows_newest_first_and_a_restore_only_where_one_can_be_done() {
        let mut st = history_state("hist-list");
        st.start();
        // before the answer
        assert!(has_text(&st.rows(), "Looking..."));
        st.on_event(&listed(three_chats()));
        let rows = st.rows();
        let at = |t: &str| rows.iter().position(|r| r.text == t).unwrap();
        assert!(at("cut") < at("Lost one") && at("Lost one") < at("Old one"));
        // project, date, size and state
        let lost = &rows[at("Lost one")];
        assert_eq!(lost.detail, "app  2026-12-10  4.0 KB");
        assert_eq!(sign(lost), ("box", Tone::Warn, "only in the backup", ""));
        // a chat with no title is its id, and with no folder its project key
        assert_eq!(rows[at("cut")].detail, "c---web  2026-12-11  5.0 KB");
        assert_eq!(
            sign(&rows[at("cut")]),
            ("cut", Tone::Warn, "shorter in Claude", "")
        );
        assert_eq!(
            sign(&rows[at("Old one")]),
            ("done", Tone::Dim, "in Claude", "")
        );
        // the marks stand in one column, with a Restore beside them or not
        assert!(rows[at("Old one")].sign.as_ref().is_some_and(|s| s.column));
        // Restore on the two that are not whole in Claude; Restore all once
        assert_eq!(lost.acts[0].id, "restore:lost");
        assert_eq!(lost.acts[0].icon, "undo");
        assert!(act(&rows, "restore:cut").is_some());
        assert!(act(&rows, "restore:old").is_none());
        assert!(pick(&rows, "restore-all").is_some());
        // the choices and the last pass are said
        assert!(pick(&rows, "hist-daily").unwrap().on);
        assert!(!pick(&rows, "hist-fh").unwrap().on);
        let last = rows
            .iter()
            .find(|r| r.text == "Last pass: 2026-12-11 11:00, 3 files copied (2.0 KB).")
            .expect("the last pass");
        assert_eq!((last.icon, last.tone), ("", Tone::Ok));
        // a custom folder has the way back
        assert!(act(&rows, "hist-default").is_some());
        // an empty mirror says how it fills
        st.on_event(&listed(json!([])));
        let rows = st.rows();
        assert!(has_text(&rows, "None yet"));
        assert!(pick(&rows, "restore-all").is_none());
        // a manifest that is refused is shown as the reason
        st.on_event(&event(
            Tag::HistoryList,
            json!({"outcome": "refused", "error": "backup.json is of a newer Chat Manager"}),
        ));
        assert!(has_text(&st.rows(), "newer Chat Manager"));
    }

    /// A state is a mark with its words as the tooltip; a state the page has
    /// no mark for keeps its words.
    #[test]
    fn a_chats_state_is_a_mark_whose_tooltip_is_its_words() {
        use crate::maint::backup::restore;
        let mut st = history_state("hist-marks");
        let chat = |state: &str| {
            json!({"provider": "claude", "id": state, "key": "k", "title": state,
                   "bytes": 1, "modified": "2026-12-01T10:00:00Z", "state": state})
        };
        let states = [
            (restore::IN_CLAUDE, "done", Tone::Dim),
            (restore::IN_CODEX, "done", Tone::Dim),
            (restore::ONLY_BACKUP, "box", Tone::Warn),
            (restore::SHORTER, "cut", Tone::Warn),
            (restore::NOT_RESTORABLE, "failed", Tone::Faint),
        ];
        let mut chats: Vec<Value> = states.iter().map(|(s, _, _)| chat(s)).collect();
        chats.push(chat("somewhere else"));
        st.on_event(&listed(Value::Array(chats)));
        let rows = st.rows();
        let of = |title: &str| rows.iter().find(|r| r.text == title).unwrap();
        for (state, mark, tone) in states {
            assert_eq!(sign(of(state)), (mark, tone, state, ""));
            assert!(!of(state).detail.contains(state), "{state}");
        }
        let odd = of("somewhere else");
        assert!(odd.sign.is_none() && odd.detail.ends_with("  somewhere else"));
    }

    #[test]
    fn a_long_list_is_cut_and_restore_all_still_takes_every_chat() {
        let mut st = history_state("hist-cap");
        let many: Vec<Value> = (0..history::CAP + 5)
            .map(|i| {
                json!({"provider": "claude", "id": format!("c{i}"), "key": "k",
                       "title": format!("chat {i:04}"), "bytes": 1,
                       "modified": format!("2026-12-01T10:{:02}:00Z", i % 60),
                       "state": "in Claude"})
            })
            .collect();
        st.on_event(&listed(Value::Array(many)));
        let rows = st.rows();
        let shown = rows.iter().filter(|r| r.text.starts_with("chat ")).count();
        assert_eq!(shown, history::CAP);
        assert!(has_text(&rows, "and 5 more; Restore all takes every chat."));
        match jobs(&st.press("restore-all")).as_slice() {
            [Job::RestorePlan(o)] => assert!(o.all && o.ids.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_restore_is_planned_first_and_runs_the_plan_it_was_shown() {
        let mut st = history_state("hist-restore");
        st.start();
        st.on_event(&listed(three_chats()));
        // Restore is a plan, not a write
        let fx = st.press("restore:lost");
        match jobs(&fx).as_slice() {
            [Job::RestorePlan(o)] => {
                assert_eq!((o.ids.clone(), o.all), (vec!["lost".to_string()], false))
            }
            other => panic!("{other:?}"),
        }
        assert!(!st.writing);
        // no plan yet: Restore does nothing
        assert!(st.press("restore-run").is_empty());
        let plan = json!({"outcome": "plan", "op": "restore", "planId": "p-1", "restorable": 1,
            "chats": [{"provider": "claude", "id": "lost", "title": "Lost one", "action": "restore",
                       "why": null, "note": null, "target": r"C:\h\.claude\projects\c---app\lost.jsonl"}]});
        st.on_event(&event(Tag::RestorePlan, plan));
        let rows = st.rows();
        assert!(has_text(&rows, "Lost one  put back"));
        assert!(has_text(&rows, "1 of 1 chat can be restored."));
        assert!(pick(&rows, "restore-run").unwrap().enabled);
        // the run carries the plan's id and its options
        let fx = st.press("restore-run");
        match jobs(&fx).as_slice() {
            [Job::RestoreRun { opts, plan_id }] => {
                assert_eq!(plan_id, "p-1");
                assert_eq!(opts.ids, ["lost"]);
            }
            other => panic!("{other:?}"),
        }
        assert!(st.writing);
        // while it runs every writing button is grey, here and on the other pages
        let rows = st.rows();
        assert!(!pick(&rows, "restore-run").unwrap().enabled);
        assert!(!pick(&rows, "hist-backup").unwrap().enabled);
        assert!(!act(&rows, "hist-pick").unwrap().enabled);
        assert!(!act(&rows, "restore:cut").unwrap().enabled);
        assert!(act(&rows, "restore-cancel").unwrap().enabled);
        assert!(st.press("hist-backup").is_empty());
        assert!(st.press("restore:cut").is_empty());
        // it ends: the list is read again and the result is said
        let fx = st.on_event(&event(
            Tag::RestoreRun,
            json!({"outcome": "restored", "chats": [], "notRestored": [{"id": "x", "why": "Claude's copy is newer"}],
                   "movedAside": [], "asideFolder": null, "todo": ["codex unarchive was not found"],
                   "failed": [], "say": "Restored 1 chat. They show in the panel after a window reload, as chatrestore's do."}),
        ));
        assert!(matches!(jobs(&fx).as_slice(), [Job::HistoryList]));
        assert!(!st.writing);
        let rows = st.rows();
        assert!(has_text(&rows, "Restored 1 chat."));
        assert!(has_text(&rows, "x: Claude's copy is newer"));
        assert!(has_text(&rows, "codex unarchive was not found"));
        assert!(pick(&rows, "restore-run").is_none(), "the plan is spent");
    }

    #[test]
    fn a_restore_that_finds_the_plan_changed_plans_again() {
        let mut st = history_state("hist-changed");
        st.on_event(&listed(three_chats()));
        st.press("restore:cut");
        st.on_event(&event(
            Tag::RestorePlan,
            json!({"outcome": "plan", "planId": "p-1", "restorable": 1, "chats": []}),
        ));
        st.press("restore-run");
        let fx = st.on_event(&event(
            Tag::RestoreRun,
            json!({"outcome": "changed", "error": "The plan changed; look again."}),
        ));
        assert!(!st.writing);
        match jobs(&fx).as_slice() {
            [Job::RestorePlan(o)] => assert_eq!(o.ids, ["cut"]),
            other => panic!("{other:?}"),
        }
        assert!(has_text(&st.rows(), "The plan changed"));
        // a plan that refuses is the reason, with no Restore under it
        st.press("restore:cut");
        st.on_event(&event(
            Tag::RestorePlan,
            json!({"outcome": "refused", "error": "there is no backup in E:\\x yet"}),
        ));
        let rows = st.rows();
        assert!(has_text(&rows, "there is no backup in"));
        assert!(pick(&rows, "restore-run").is_none());
    }

    #[test]
    fn back_up_now_is_a_write_and_the_ticks_and_folder_are_set_at_once() {
        let mut st = history_state("hist-backup");
        st.on_event(&listed(three_chats()));
        match jobs(&st.press("hist-backup")).as_slice() {
            [Job::BackupRun] => {}
            other => panic!("{other:?}"),
        }
        assert!(st.writing);
        assert!(!pick(&st.rows(), "hist-backup").unwrap().enabled);
        // a progress line is the status; the outcome frees the page and
        // reads the list again
        st.on_event(&event(
            Tag::BackupRun,
            crate::maint::out::step("files", 2, 9),
        ));
        assert_eq!(st.status, "files: 2 of 9");
        let fx = st.on_event(&event(
            Tag::BackupRun,
            json!({"outcome": "partly", "dir": "E:\\", "copied": 4, "bytes": 9,
                   "failed": [{"path": "a", "why": "x"}, {"path": "b", "why": "y"}]}),
        ));
        assert!(!st.writing && st.status.is_empty());
        assert!(matches!(jobs(&fx).as_slice(), [Job::HistoryList]));
        assert!(has_text(
            &st.rows(),
            "Backed up, partly: 2 files could not be copied."
        ));
        st.press("hist-backup");
        st.on_event(&event(
            Tag::BackupRun,
            json!({"outcome": "refused", "error": "a backup pass is running"}),
        ));
        assert!(has_text(&st.rows(), "a backup pass is running"));

        // the ticks write the choice at once, one at a time
        match jobs(&st.tick("hist-daily", false)).as_slice() {
            [Job::HistorySet(c)] => assert_eq!(
                (c.daily, c.file_history, c.dir.clone()),
                (Some(false), None, None)
            ),
            other => panic!("{other:?}"),
        }
        assert!(!st.history.daily);
        match jobs(&st.tick("hist-fh", true)).as_slice() {
            [Job::HistorySet(c)] => assert_eq!((c.daily, c.file_history), (None, Some(true))),
            other => panic!("{other:?}"),
        }
        // Pick folder... is a dialog; its answer is the folder, Cancel nothing
        assert!(matches!(
            st.press("hist-pick").as_slice(),
            [Effect::Dialog(Dialog::BackupFolder)]
        ));
        assert!(st.dialog_done(Dialog::BackupFolder, None).is_empty());
        match jobs(&st.dialog_done(Dialog::BackupFolder, Some(PathBuf::from(r"F:\chats"))))
            .as_slice()
        {
            [Job::HistorySet(c)] => assert_eq!(c.dir.as_deref(), Some(r"F:\chats")),
            other => panic!("{other:?}"),
        }
        // the new folder's chats are not the old one's: the list is read again
        let fx = st.on_event(&event(
            Tag::HistorySet,
            json!({"outcome": "changed", "dir": r"F:\chats", "daily": false, "fileHistory": true}),
        ));
        assert!(matches!(jobs(&fx).as_slice(), [Job::HistoryList]));
        assert!(st.history.chats.is_empty());
        // and the last pass, which went elsewhere, says so
        assert!(has_text(&st.rows(), "That pass went to E:\\Backups\\chats"));
        // the default folder is one press away, and a tick of the same
        // folder does not read the list again
        match jobs(&st.press("hist-default")).as_slice() {
            [Job::HistorySet(c)] => assert_eq!(c.dir.as_deref(), Some("")),
            other => panic!("{other:?}"),
        }
        let fx = st.on_event(&event(
            Tag::HistorySet,
            json!({"outcome": "changed", "dir": r"F:\chats", "daily": true, "fileHistory": true}),
        ));
        assert!(fx.is_empty());
        // Open folder is the folder in use
        match st.press("hist-open").as_slice() {
            [Effect::Open(p)] => assert_eq!(p, &PathBuf::from(r"F:\chats")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_history_page_says_how_an_archived_chat_comes_back() {
        // the list holds no archived chat; a row says where those are and
        // how to bring one back (spec 6.5), and Open folder opens both
        let (mut st, d) = state("hist-archived", &args(Page::History, None));
        st.history.sync_roots = Vec::new();
        let rows = st.rows();
        // the whole how-to behind the heading's mark, its first sentence shown
        let head = rows.iter().find(|r| r.text == "Archived chats").unwrap();
        assert_eq!(
            (head.kind, head.icon, head.icon_tip),
            (Kind::Head, "info", history::ARCHIVED_LINE)
        );
        for words in ["copy its folder into data\\archive", "chatrestore"] {
            assert!(head.icon_tip.contains(words), "{words}");
            assert!(!has_text(&rows, words), "{words}");
        }
        assert!(has_text(&rows, "chatq\\archive folder, not in this list."));
        // no data/archive yet: only the mirror is opened
        assert_eq!(st.press("hist-open").len(), 1);
        fs::create_dir_all(d.join("archive")).unwrap();
        match st.press("hist-open").as_slice() {
            [Effect::Open(m), Effect::Open(a)] => {
                assert_eq!(m, &PathBuf::from(&st.history.dir));
                assert_eq!(a, &d.join("archive"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_tick_that_was_not_written_is_read_back_and_not_shown_as_set() {
        let mut st = history_state("hist-tick-refused");
        st.on_event(&listed(three_chats()));
        assert!(st.history.daily);
        st.tick("hist-daily", false);
        assert!(!st.history.daily, "shown at once");
        // choices.json was not written: the page reads what is kept
        let fx = st.on_event(&event(
            Tag::HistorySet,
            json!({"outcome": "refused", "error": "choices.json was not written"}),
        ));
        assert!(matches!(jobs(&fx).as_slice(), [Job::HistoryList]));
        assert!(has_text(&st.rows(), "choices.json was not written"));
        st.on_event(&listed(three_chats()));
        assert!(st.history.daily, "the kept choice is shown again");
        assert!(has_text(&st.rows(), "choices.json was not written"));
    }

    #[test]
    fn the_history_page_reads_its_choices_and_the_last_pass_when_it_opens() {
        let d = scratch("pages", "hist-new");
        let setup = d.join("setup");
        fs::create_dir_all(&setup).unwrap();
        fs::write(
            setup.join("choices.json"),
            r#"{"history":{"dir":"E:\\Backups\\chats","daily":true,"fileHistory":true}}"#,
        )
        .unwrap();
        fs::write(
            setup.join("backup-last.json"),
            r#"{"at":"2026-12-12T08:30:00Z","dir":"E:\\Backups\\chats","outcome":"backedUp","copied":0,"bytes":0}"#,
        )
        .unwrap();
        let st = State::new(&args(Page::History, None), &setup, "x", None, "2026-12-12");
        let rows = st.rows();
        assert!(
            rows.iter()
                .any(|r| r.icon == "folder" && r.text == r"E:\Backups\chats")
        );
        assert!(pick(&rows, "hist-daily").unwrap().on && pick(&rows, "hist-fh").unwrap().on);
        assert!(has_text(
            &rows,
            "Last pass: 2026-12-12 08:30, 0 files copied (0 B)."
        ));
        // none chosen: the default folder, spelled out, and no way back to it
        let (st, d2) = state("hist-default", &args(Page::History, None));
        let rows = st.rows();
        assert!(has_text(&rows, "backups"), "{:?}", rows[0]);
        assert!(has_text(&rows, "No pass yet."));
        assert!(act(&rows, "hist-default").is_none());
        let _ = d2;
    }

    // ---- the Check page -----------------------------------------------------

    fn check_state(name: &str) -> State {
        let (st, _) = state(name, &args(Page::Check, None));
        st
    }

    fn privacy_row(id: &str, state: &str) -> Value {
        let item = privacy::find(id).unwrap();
        json!({"id": id, "text": item.words, "scope": item.scope.word(), "chosen": true,
               "state": state, "now": "Enabled = 1", "wanted": "Enabled = 0", "apply": true})
    }

    fn checked(items: Value) -> Event {
        event(Tag::CheckRun, json!({"outcome": "checked", "items": items}))
    }

    fn check_plan(ids: &[&str], writes: u64, asks: bool) -> Event {
        let rows: Vec<Value> = ids
            .iter()
            .map(|i| {
                json!({"id": i, "text": i, "action": "write", "now": "Enabled = 1",
                       "wanted": "Enabled = 0", "files": []})
            })
            .collect();
        event(
            Tag::ApplyPlan,
            json!({"outcome": "plan", "planId": "p1", "writes": writes,
                   "asksWindows": asks, "rows": rows}),
        )
    }

    #[test]
    fn the_check_page_asks_for_its_list_once_when_first_shown() {
        // the window opens on Export: no check, which may run `claude plugin list`
        let (mut st, _) = state("chk-lazy", &args(Page::Export, None));
        assert!(!jobs(&st.start()).iter().any(|j| matches!(j, Job::CheckRun)));
        let fx = st.go(Page::Check);
        assert!(matches!(jobs(&fx).as_slice(), [Job::CheckRun]));
        assert!(st.go(Page::Export).is_empty());
        assert!(st.go(Page::Check).is_empty(), "asked once");
        // the window opened on Check
        let mut st = check_state("chk-lazy-open");
        assert!(jobs(&st.start()).iter().any(|j| matches!(j, Job::CheckRun)));
        // the rows say it is looking until the list comes
        assert!(has_text(&st.rows(), "Looking..."));
    }

    #[test]
    fn the_check_page_lists_each_row_with_its_state_and_offers_apply_for_those_that_differ() {
        let mut st = check_state("chk-rows");
        st.start();
        st.export.privacy = ["advertising-id", "location"].map(String::from).into();
        st.on_event(&checked(json!([
            privacy_row("advertising-id", "differs"),
            privacy_row("location", "as chosen"),
            {"id": "chatq-ask", "text": "Chat Manager's Claude Code plugin", "scope": "user",
             "chosen": true, "state": "absent", "now": "not installed",
             "wanted": "the watcher puts it in place", "apply": false},
        ])));
        let rows = st.rows();
        // the line of the page has the icon that reads again
        assert_eq!(rows[0].text, check::LINE);
        assert!(rows[0].acts[0].id == "chk-again" && rows[0].acts[0].enabled);
        // one row differs and Apply writes it; chatq-ask has no Apply
        assert!(has_text(&rows, "1 row differs from what you chose."));
        let apply = pick(&rows, "chk-apply").unwrap();
        assert!(apply.enabled && apply.write && apply.main, "{apply:?}");
        // the table: its head, a row for each item, then the others
        let head = rows.iter().find(|r| r.kind == Kind::Cols).unwrap();
        assert_eq!(
            (
                head.text.as_str(),
                head.value.as_str(),
                head.detail.as_str()
            ),
            ("Item", "Now", "Wanted")
        );
        let table = |rows: &[Row]| -> Vec<Row> {
            rows.iter()
                .filter(|r| r.kind == Kind::Cells)
                .cloned()
                .collect()
        };
        let cells = table(&rows);
        let mut all: Vec<String> = privacy::CATALOG
            .iter()
            .map(|i| format!("chk:{}", i.id))
            .collect();
        all.push("chk:chatq-ask".into());
        assert_eq!(
            cells.iter().map(|r| &r.id).collect::<Vec<_>>(),
            all.iter().collect::<Vec<_>>()
        );
        // "not installed" is a dim cross under *Now*, the word its tooltip
        let ask = row(&rows, "chk:chatq-ask");
        assert_eq!(ask.value, "not installed");
        assert_eq!(sign(ask), ("failed", Tone::Dim, "not installed", ""));
        assert!(row(&rows, "chk:advertising-id").sign.is_none());
        // and "installed" the done mark
        let mut st2 = check_state("chk-installed");
        st2.start();
        st2.on_event(&checked(json!([
            {"id": "chatq-ask", "text": "Chat Manager's Claude Code plugin",
             "state": "as chosen", "now": "installed", "wanted": "w", "apply": false},
        ])));
        let rows2 = st2.rows();
        assert_eq!(
            sign(row(&rows2, "chk:chatq-ask")),
            ("done", Tone::Dim, "installed", "")
        );
        // what is not as chosen stands out, and nothing else does
        let ad = row(&rows, "chk:advertising-id");
        assert_eq!(
            (ad.value.as_str(), ad.detail.as_str(), ad.tone, ad.on),
            ("Enabled = 1", "Enabled = 0", Tone::Warn, true)
        );
        assert_eq!(row(&rows, "chk:location").tone, Tone::Dim);
        // a row that is no choice of the user's is ticked for good
        let ask = row(&rows, "chk:chatq-ask");
        assert!(ask.on && !ask.enabled, "{ask:?}");
        assert_eq!(ask.tip, "Always checked");
        assert!(st.tick("chk:chatq-ask", false).is_empty());
        // one unticked keeps its place, with nothing said of it
        st.export.privacy = ["advertising-id".to_string()].into();
        let rows = st.rows();
        assert_eq!(table(&rows).len(), cells.len());
        let loc = row(&rows, "chk:location");
        assert!(!loc.on && loc.enabled, "{loc:?}");
        assert!(loc.value.is_empty() && loc.detail.is_empty(), "{loc:?}");
        for (c, item) in table(&rows).iter().zip(privacy::CATALOG) {
            assert_eq!(c.on, item.id == "advertising-id", "{}", item.id);
        }
    }

    #[test]
    fn nothing_differing_says_so_and_leaves_apply_off() {
        let mut st = check_state("chk-clean");
        st.start();
        st.on_event(&checked(json!([privacy_row("location", "as chosen")])));
        let rows = st.rows();
        assert!(has_text(&rows, "Everything checked is as you chose it."));
        assert!(!pick(&rows, "chk-apply").unwrap().enabled);
        // a row that differs but has no Apply does not turn it on
        st.on_event(&checked(json!([{"id": "your-hooks", "text": "Your hooks",
            "scope": "user", "chosen": true, "state": "differs", "now": "x", "wanted": "y",
            "apply": false}])));
        assert!(!pick(&st.rows(), "chk-apply").unwrap().enabled);
        assert!(st.press("chk-apply").is_empty());
        // a refused check shows why, and no rows
        st.on_event(&event(
            Tag::CheckRun,
            json!({"outcome": "refused", "error": "the list could not be read"}),
        ));
        let rows = st.rows();
        let e = rows.iter().find(|r| r.tone == Tone::Error).unwrap();
        assert_eq!(e.text, "the list could not be read");
    }

    #[test]
    fn apply_plans_first_then_runs_that_plan_and_looks_again() {
        let mut st = check_state("chk-apply");
        st.start();
        st.on_event(&checked(json!([
            privacy_row("advertising-id", "differs"),
            privacy_row("location", "absent"),
            privacy_row("feedback-prompts", "as chosen"),
        ])));
        // Apply plans the rows that differ and writes nothing
        let fx = st.press("chk-apply");
        match jobs(&fx).as_slice() {
            [Job::ApplyPlan(ids)] => assert_eq!(ids, &["advertising-id", "location"]),
            other => panic!("{other:?}"),
        }
        assert!(!st.writing, "a plan writes nothing");
        assert!(!pick(&st.rows(), "chk-apply").unwrap().enabled);
        st.on_event(&check_plan(&["advertising-id", "location"], 2, true));
        let rows = st.rows();
        assert!(
            has_text(&rows, check::UAC_LINE),
            "UAC is said before the click"
        );
        assert!(has_text(&rows, "2 rows to write."));
        let run = pick(&rows, "chk-run").unwrap();
        assert!(run.enabled && run.write);
        // Apply runs this plan's id for these rows, and the window is writing
        let fx = st.press("chk-run");
        match jobs(&fx).as_slice() {
            [Job::ApplyRun { ids, plan_id }] => {
                assert_eq!(ids, &["advertising-id", "location"]);
                assert_eq!(plan_id, "p1");
            }
            other => panic!("{other:?}"),
        }
        assert!(st.writing);
        // every other writing button is greyed meanwhile
        assert!(!pick(&st.rows(), "chk-run").is_some_and(|r| r.enabled));
        // an answer: the result is shown and the machine is read again
        let fx = st.on_event(&event(
            Tag::ApplyRun,
            json!({"outcome": "applied", "backup": r"C:\t\data\backups\apply-1",
                   "items": [{"id": "advertising-id", "ok": true},
                             {"id": "location", "ok": true}], "failed": []}),
        ));
        assert!(!st.writing);
        assert!(matches!(jobs(&fx).as_slice(), [Job::CheckRun]));
        let rows = st.rows();
        assert!(has_text(&rows, "Applied"));
        // a done item is its id after the done mark
        let done = rows.iter().find(|r| r.text == "advertising-id").unwrap();
        assert_eq!(
            (done.icon, done.icon_tip, done.tone),
            ("done", "done", Tone::Ok)
        );
        assert!(has_text(
            &rows,
            r"The old values are kept in C:\t\data\backups\apply-1."
        ));
        assert!(pick(&rows, "chk-run").is_none(), "the plan is spent");
    }

    #[test]
    fn a_changed_machine_plans_again_and_a_declined_uac_is_shown() {
        let mut st = check_state("chk-changed");
        st.start();
        st.on_event(&checked(json!([privacy_row("location", "absent")])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["location"], 1, true));
        st.press("chk-run");
        // the plan was not the shown one: nothing written, the new plan asked
        let fx = st.on_event(&event(
            Tag::ApplyRun,
            json!({"outcome": "changed", "error": "the PC changed since it was shown: look again"}),
        ));
        assert!(!st.writing);
        match jobs(&fx).as_slice() {
            [Job::ApplyPlan(ids)] => assert_eq!(ids, &["location"]),
            other => panic!("{other:?}"),
        }
        assert!(has_text(&st.rows(), "look again"));
        st.on_event(&check_plan(&["location"], 1, true));
        st.press("chk-run");
        // a declined UAC: partly, and the row says why
        let fx = st.on_event(&event(
            Tag::ApplyRun,
            json!({"outcome": "partly", "backup": null,
                   "items": [{"id": "location", "ok": false, "why": "not applied (UAC declined)"}],
                   "failed": [{"id": "location", "why": "not applied (UAC declined)"}]}),
        ));
        assert!(matches!(jobs(&fx).as_slice(), [Job::CheckRun]));
        let rows = st.rows();
        assert!(has_text(&rows, "Applied, partly"));
        let bad = rows
            .iter()
            .find(|r| r.text == "location: not applied (UAC declined)")
            .unwrap();
        // a failure is said in words, with no mark beside them
        assert_eq!((bad.icon, bad.tone), ("", Tone::Error));
        // a refusal is said, and the list is read again
        let fx = st.on_event(&event(
            Tag::ApplyRun,
            json!({"outcome": "refused", "error": "the backup folder could not be made"}),
        ));
        assert!(matches!(jobs(&fx).as_slice(), [Job::CheckRun]));
        assert!(has_text(&st.rows(), "the backup folder could not be made"));
        // Cancel drops a plan
        st.on_event(&checked(json!([privacy_row("location", "absent")])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["location"], 1, false));
        assert!(!has_text(&st.rows(), check::UAC_LINE));
        st.press("chk-cancel");
        assert!(pick(&st.rows(), "chk-run").is_none());
    }

    #[test]
    fn a_plan_with_nothing_to_write_has_no_apply_to_press() {
        let mut st = check_state("chk-nothing");
        st.start();
        st.on_event(&checked(json!([privacy_row("location", "absent")])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["location"], 0, false));
        assert!(!pick(&st.rows(), "chk-run").unwrap().enabled);
        assert!(st.press("chk-run").is_empty());
        assert!(!st.writing);
    }

    #[test]
    fn a_tick_on_the_check_page_changes_the_choices_and_never_the_machine() {
        let mut st = check_state("chk-tick");
        st.start();
        st.on_event(&checked(json!([privacy_row("location", "differs")])));
        st.export.privacy.insert("location".into());
        let fx = st.tick("chk:location", false);
        // the choice is written, then the list is read again: in that order
        match fx.as_slice() {
            [
                Effect::Job(Job::Choose(ChooseOp::Item(id, false))),
                Effect::Job(Job::CheckRun),
            ] => assert_eq!(id, "location"),
            other => panic!("{other:?}"),
        }
        assert!(!st.export.privacy.contains("location"));
        assert!(!st.writing, "a tick writes no machine value");
        // ticking an item that was not chosen brings it in
        let fx = st.tick("chk:env-dotnet-telemetry", true);
        assert!(matches!(
            jobs(&fx).as_slice(),
            [Job::Choose(ChooseOp::Item(_, true)), Job::CheckRun]
        ));
        assert!(st.export.privacy.contains("env-dotnet-telemetry"));
        // a plan shown for the old choices is dropped
        st.on_event(&checked(json!([privacy_row("advertising-id", "absent")])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["advertising-id"], 1, false));
        st.tick("chk:advertising-id", false);
        assert!(pick(&st.rows(), "chk-run").is_none());
    }

    #[test]
    fn a_plan_shown_is_dropped_when_the_choices_change_from_another_page() {
        // the plan lists `location`; the user unticks it on the Export part
        let mut st = check_state("chk-plan-stale");
        st.start();
        st.on_event(&checked(json!([
            privacy_row("location", "absent"),
            privacy_row("advertising-id", "differs"),
        ])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["location", "advertising-id"], 2, true));
        assert!(pick(&st.rows(), "chk-run").is_some());
        st.go(Page::Export);
        st.tick("priv:location", false);
        st.go(Page::Check);
        assert!(
            pick(&st.rows(), "chk-run").is_none(),
            "the old plan is gone"
        );
        assert!(st.press("chk-run").is_empty(), "and cannot be run");
        // the list that comes does not bring it back
        st.on_event(&checked(json!([privacy_row("advertising-id", "differs")])));
        assert!(pick(&st.rows(), "chk-run").is_none());
        assert!(st.press("chk-run").is_empty());

        // a plan still being made when the choices change is dropped on arrival
        st.press("chk-apply");
        assert!(st.check.planning);
        st.go(Page::Export);
        st.tick("priv:advertising-id", false);
        st.go(Page::Check);
        st.on_event(&check_plan(&["advertising-id"], 1, false));
        assert!(
            pick(&st.rows(), "chk-run").is_none(),
            "a late plan is not shown"
        );
        assert!(st.press("chk-run").is_empty());
        assert!(!st.check.planning);
        // and the next Apply plans again, and is shown
        st.on_event(&checked(json!([privacy_row("advertising-id", "differs")])));
        st.press("chk-apply");
        st.on_event(&check_plan(&["advertising-id"], 1, false));
        assert!(pick(&st.rows(), "chk-run").is_some());
    }

    #[test]
    fn what_changes_the_machine_or_the_choices_makes_the_next_showing_read_again() {
        let mut st = check_state("chk-stale");
        st.start();
        st.on_event(&checked(json!([])));
        assert!(st.go(Page::Check).is_empty());
        // Export's tick, Take this PC's values, an Import, a history change
        st.go(Page::Export);
        st.tick("priv:location", true);
        assert!(matches!(
            jobs(&st.go(Page::Check)).as_slice(),
            [Job::CheckRun]
        ));
        st.go(Page::Export);
        st.press("take-pc");
        assert!(matches!(
            jobs(&st.go(Page::Check)).as_slice(),
            [Job::CheckRun]
        ));
        st.go(Page::Export);
        st.on_event(&event(Tag::ImportRun, json!({"outcome": "imported"})));
        assert!(matches!(
            jobs(&st.go(Page::Check)).as_slice(),
            [Job::CheckRun]
        ));
        st.go(Page::Export);
        st.on_event(&event(Tag::BackupRun, json!({"outcome": "backedUp"})));
        assert!(matches!(
            jobs(&st.go(Page::Check)).as_slice(),
            [Job::CheckRun]
        ));
        // a second window's ask for the page
        st.go(Page::Export);
        let ask = Ask {
            page: Some(PageId::Check),
            source: None,
            at: "2026-12-12T10:00:00.000Z".into(),
        };
        assert!(
            jobs(&st.on_ask(&ask)).is_empty(),
            "nothing stale: no new check"
        );
    }

    #[test]
    fn the_import_result_counts_the_privacy_items_it_wrote() {
        let done = json!({"outcome": "imported", "backup": r"C:\b", "privacy": [
            {"id": "advertising-id", "ok": true}, {"id": "location", "ok": true},
            {"id": "inking-typing", "ok": false, "why": "x"}], "failed": [],
            "notes": [], "todo": []});
        let rows = import_result_rows(&done, false);
        assert!(
            has_text(&rows, "Privacy and updates: 2 items written."),
            "{:?}",
            texts(&rows)
        );
        let none = json!({"outcome": "imported", "privacy": [], "failed": []});
        assert!(!has_text(
            &import_result_rows(&none, false),
            "Privacy and updates"
        ));
    }

    #[test]
    fn the_import_result_counts_its_files_as_four_figures() {
        let done = json!({"outcome": "partly", "privacy": [], "failed": [],
            "files": {"new": 3, "replace": 1, "merge": 0, "kept": 12}});
        let rows = import_result_rows(&done, false);
        let r = rows.iter().find(|r| r.kind == Kind::Figures).unwrap();
        let figures: Vec<_> = r
            .choices
            .iter()
            .map(|c| (c.id.as_str(), c.text.as_str()))
            .collect();
        assert_eq!(
            figures,
            [
                ("new", "3"),
                ("replaced", "1"),
                ("merged", "0"),
                ("kept", "12")
            ]
        );
        // the sentence is still the row's words, and its tooltip
        let said = "3 new, 1 replaced, 0 merged, 12 kept as they were.";
        assert_eq!((r.text.as_str(), r.tip.as_str()), (said, said));
        assert_eq!(r.tone, Tone::Warn);
    }

    /// A project moved and a setting that differs are two values with an arrow
    /// between them, the sentence in its tooltip.
    #[test]
    fn a_move_and_a_setting_are_two_values_with_an_arrow_between_them() {
        let (mut st, _) = state("import-arrows", &args(Page::Import, None));
        st.on_event(&event(
            Tag::ImportPlan,
            json!({"outcome": "plan", "planId": "p", "blockers": [], "missing": [],
                   "groups": [], "files": [], "installs": [], "privacy": [],
                   "maps": [{"key": "C--old", "to": r"C:\new", "by": "name"}],
                   "chatManager": {"installed": true, "keys": [
                       {"key": "theme", "here": "dark", "zip": "light", "pick": false}]}}),
        ));
        let rows = st.rows();
        let moved = rows.iter().find(|r| r.text == "Project C--old").unwrap();
        assert_eq!(
            sign(moved),
            (
                "arrow",
                Tone::Dim,
                r"Project C--old moves to C:\new (name)",
                r"C:\new (name)"
            )
        );
        let key = row(&rows, "pick:c:theme");
        assert_eq!(key.detail, "\"dark\"");
        assert_eq!(
            sign(key),
            (
                "arrow",
                Tone::Dim,
                "here \"dark\", zip \"light\"",
                "\"light\""
            )
        );
    }

    /// A counted step has a bar beside its words, until the status line says
    /// something else.
    #[test]
    fn a_counted_step_has_a_bar_until_the_status_says_something_else() {
        let (mut st, _) = state("step-bar", &args(Page::Export, None));
        assert!(st.progress().is_none());
        st.on_event(&event(
            Tag::ExportPlan,
            json!({"kind": "step", "step": "zip", "item": "claude/skills", "done": 3, "of": 12}),
        ));
        assert_eq!(st.status, "zip claude/skills: 3 of 12");
        let step = st.progress().unwrap();
        assert_eq!(
            (step.words.as_str(), step.percent),
            ("zip claude/skills", 25)
        );
        st.status = "Applying...".into();
        assert!(st.progress().is_none());
        // a note and a step that counts nothing keep their words alone
        for line in [
            json!({"kind": "note", "text": "a note"}),
            json!({"kind": "step", "step": "zip", "done": 0, "of": 0}),
        ] {
            st.on_event(&event(Tag::ExportPlan, line));
            assert!(st.progress().is_none(), "{}", st.status);
        }
    }

    // ---- the Setup page -----------------------------------------------------

    fn setup_state(name: &str) -> State {
        let (st, _) = state(name, &args(Page::Setup, None));
        st
    }

    /// The setup view's answer for `section` and `project`, as view::run says it.
    fn viewed(section: &str, project: Option<&str>, rows: Value) -> Event {
        event(
            Tag::SetupView,
            json!({"outcome": "view", "section": section, "project": project,
                   "header": [], "notes": [], "rows": rows}),
        )
    }

    fn vrow(name: &str, detail: &str, scope: &str, from: &str, state: &str, note: &str) -> Value {
        json!({"name": name, "detail": detail, "scope": scope, "from": from,
               "state": state, "note": note})
    }

    /// The view jobs of `fx`, as `(section, project)`.
    fn asked(fx: &[Effect]) -> Vec<(String, Option<PathBuf>)> {
        jobs(fx)
            .iter()
            .filter_map(|j| match j {
                Job::SetupView(o) => Some((o.section.clone(), o.project.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_setup_page_asks_for_its_projects_and_first_section_once_when_first_shown() {
        // the window opens on Export: nothing of Setup is read yet
        let (mut st, _) = state("setup-lazy", &args(Page::Export, None));
        let fx = st.start();
        assert!(
            !jobs(&fx)
                .iter()
                .any(|j| matches!(j, Job::SetupView(_) | Job::SetupProjects))
        );
        let fx = st.go(Page::Setup);
        assert!(matches!(jobs(&fx)[0], Job::SetupProjects));
        assert_eq!(asked(&fx), [("plugins".to_string(), None)]);
        assert!(st.go(Page::Setup).is_empty(), "asked once");
        // the window opened on Setup
        let mut st = setup_state("setup-open");
        let fx = st.start();
        assert!(jobs(&fx).iter().any(|j| matches!(j, Job::SetupProjects)));
        assert_eq!(asked(&fx).len(), 1);
        // it reads, so no write greys anything
        assert!(!st.writing);
    }

    #[test]
    fn the_show_dropdown_lists_the_sections_and_a_pick_asks_for_that_one() {
        let mut st = setup_state("setup-pick");
        st.start();
        let rows = st.rows();
        let show = row(&rows, "su-sec");
        assert_eq!((show.text.as_str(), show.shown()), ("Show", "Plugins"));
        assert_eq!(show.tip, setup::LINE);
        assert_eq!(
            show.choices
                .iter()
                .map(|c| (c.id.as_str(), c.text.as_str()))
                .collect::<Vec<_>>(),
            [
                ("su-sec:plugins", "Plugins"),
                ("su-sec:skills", "Skills"),
                ("su-sec:hooks", "Hooks"),
                ("su-sec:mcp", "MCP servers"),
                ("su-sec:permissions", "Permissions"),
                ("su-sec:vscode", "VS Code"),
                ("su-sec:files", "Files"),
            ]
        );
        let fx = st.press("su-sec:hooks");
        assert_eq!(asked(&fx), [("hooks".to_string(), None)]);
        let rows = st.rows();
        assert_eq!(row(&rows, "su-sec").shown(), "Hooks");
        assert!(
            rows.iter()
                .any(|r| r.kind == Kind::Head && r.text == "Hooks")
        );
        // the deep word still picks one
        let fx = st.pick("setup:skills");
        assert_eq!(asked(&fx), [("skills".to_string(), None)]);
        assert_eq!(row(&st.rows(), "su-sec").shown(), "Skills");
        // an unknown section is nothing; so is a page that is none
        assert!(st.press("su-sec:nowhere").is_empty());
        assert!(st.pick("setup:nowhere").is_empty());
        assert!(st.pick("nowhere").is_empty());
        // a section picked from another page brings Setup
        let (mut st, _) = state("setup-pick-away", &args(Page::Export, None));
        st.start();
        let fx = st.pick("setup:files");
        assert_eq!(st.page, Page::Setup);
        assert_eq!(asked(&fx), [("files".to_string(), None)]);
    }

    #[test]
    fn a_view_shows_each_row_with_its_scope_state_and_where_it_comes_from() {
        let mut st = setup_state("setup-rows");
        st.start();
        assert!(has_text(&st.rows(), "Looking..."));
        st.on_event(&event(
            Tag::SetupView,
            json!({"outcome": "view", "section": "plugins", "project": null,
                   "header": ["No project is picked: only the user and managed scopes are shown."],
                   "notes": ["a.json is not JSON"],
                   "rows": [
                     vrow("a@m", "enabled; installed 1.0", "local", r"C:\p\.claude\settings.local.json", "in effect", ""),
                     vrow("a@m", "disabled", "user", r"C:\u\settings.json", "overridden by local", ""),
                     vrow("m", "marketplace; owner/repo", "user", r"C:\m", "in effect", ""),
                     vrow("Bash(ls)", "", "managed", "", "deny wins", "also in deny"),
                   ]}),
        ));
        let rows = st.rows();
        let t = texts(&rows);
        assert!(
            t.iter().any(|x| x.starts_with("No project is picked")),
            "{t:?}"
        );
        assert!(has_text(&rows, "a.json is not JSON"));
        let first = rows
            .iter()
            .find(|r| r.text == "a@m  -  enabled; installed 1.0")
            .unwrap();
        // in effect says nothing: the scope alone
        assert_eq!((first.detail.as_str(), first.tone), ("local", Tone::Normal));
        let over = rows.iter().find(|r| r.text == "a@m  -  disabled").unwrap();
        assert_eq!(
            (over.detail.as_str(), over.tone),
            ("user, overridden by local", Tone::Dim)
        );
        assert!(has_text(&rows, r"C:\p\.claude\settings.local.json"));
        // deny wins is a warning; a row with no folder says its note alone
        let deny = rows.iter().find(|r| r.text == "Bash(ls)").unwrap();
        assert_eq!(
            (deny.detail.as_str(), deny.tone),
            ("managed, deny wins", Tone::Warn)
        );
        assert!(rows.iter().all(|r| r.sign.is_none() && r.icon.is_empty()));
        assert!(
            rows.iter()
                .any(|r| r.kind == Kind::Text && r.text == "also in deny")
        );
        assert!(has_text(&rows, "4 rows"));
        // Details only on the plugin in effect, not the overridden one nor the
        // marketplace, and on its own row
        let details: Vec<_> = rows
            .iter()
            .flat_map(|r| r.acts.iter().map(move |a| (r.text.as_str(), a)))
            .filter(|(_, a)| a.id.starts_with("su-details:"))
            .collect();
        assert_eq!(details.len(), 1);
        let (on, icon) = details[0];
        assert_eq!(on, "a@m  -  enabled; installed 1.0");
        assert_eq!(
            (icon.id.as_str(), icon.icon, icon.tip.as_str()),
            ("su-details:a@m", "info", "Details")
        );
        // nothing here is a write but the token saver's dropdown on top
        assert!(rows.iter().filter(|r| r.id != "su-saver").all(|r| !r.write));
    }

    #[test]
    fn a_section_with_no_rows_says_so_and_a_refusal_shows_why() {
        let mut st = setup_state("setup-empty");
        st.start();
        st.on_event(&viewed("plugins", None, json!([])));
        assert!(has_text(&st.rows(), "Nothing here."));
        let fx = st.press("su-again");
        assert_eq!(asked(&fx), [("plugins".to_string(), None)]);
        assert!(
            jobs(&fx).iter().any(|j| matches!(j, Job::SetupProjects)),
            "the projects too"
        );
        assert!(has_text(&st.rows(), "Looking..."));
        assert!(
            !act(&st.rows(), "su-again").unwrap().enabled,
            "not while one is out"
        );
        st.on_event(&event(
            Tag::SetupView,
            json!({"outcome": "refused", "error": "that did not work"}),
        ));
        let rows = st.rows();
        assert!(
            rows.iter()
                .any(|r| r.text == "that did not work" && r.tone == Tone::Error)
        );
        assert!(act(&rows, "su-again").unwrap().enabled);
        // showing the page again does not ask again over a refusal
        assert!(asked(&st.go(Page::Setup)).is_empty());
    }

    /// The saver dropdown's choices of a Setup page: (id, on) of each.
    fn savers(rows: &[Row]) -> Vec<(String, bool)> {
        row(rows, "su-saver")
            .choices
            .iter()
            .map(|c| (c.id.clone(), c.on))
            .collect()
    }

    #[test]
    fn the_setup_page_has_the_token_savers_dropdown_on_top() {
        let d = scratch("pages", "setup-saver");
        let setup = d.join("setup");
        fs::create_dir_all(&setup).unwrap();
        fs::write(
            setup.join("choices.json"),
            r#"{"format":1,"tokenSaver":"warn"}"#,
        )
        .unwrap();
        let mut st = State::new(
            &args(Page::Setup, None),
            &setup,
            "default",
            None,
            "2026-12-12",
        );
        st.start();
        let rows = st.rows();
        // the three dropdowns, before the section's head
        assert_eq!(
            rows.iter()
                .take(3)
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["su-sec", "su-proj", "su-saver"]
        );
        // Off, Warn, Deny, the chosen one on
        assert_eq!(
            savers(&rows),
            [
                ("su-saver:off".to_string(), false),
                ("su-saver:warn".to_string(), true),
                ("su-saver:deny".to_string(), false),
            ]
        );
        let saver = row(&rows, "su-saver");
        assert_eq!(
            (saver.text.as_str(), saver.tip.as_str(), saver.shown()),
            ("Token saver", setup::SAVER_LINE, "Warn")
        );
        // the pick writes, so it is grey while a write runs; each choice has
        // its own tip
        assert!(saver.kind == Kind::Choice && !saver.multi && saver.write && saver.enabled);
        assert!(
            saver.choices[1]
                .tip
                .contains("the model is told to wait in the background next time")
        );
        st.writing = true;
        assert!(!row(&st.rows(), "su-saver").enabled);
        // a pick while a write runs is dropped
        assert!(st.press("su-saver:deny").is_empty());
        st.writing = false;

        // a pick is a job that writes, so the window is writing until it answers
        let fx = st.press("su-saver:deny");
        assert!(matches!(jobs(&fx)[..], [Job::Saver(m)] if m == "deny"));
        assert!(st.writing);
        // a mode that is none is nothing
        st.writing = false;
        assert!(st.press("su-saver:loud").is_empty());
        assert!(!st.writing);
        // progress of the plugin step is the status; the answer is the page's
        st.writing = true;
        st.on_event(&event(
            Tag::Saver,
            json!({"kind": "step", "step": "plugin", "done": 0, "of": 1}),
        ));
        assert!(st.writing && !st.status.is_empty());
        st.on_event(&event(
            Tag::Saver,
            json!({"outcome": "saver", "mode": "deny", "plugin": "installed", "say": "x"}),
        ));
        assert!(!st.writing && st.status.is_empty());
        let rows = st.rows();
        assert_eq!(savers(&rows)[2], ("su-saver:deny".to_string(), true));
        let said = rows
            .iter()
            .find(|r| r.text.starts_with("Token saver: Deny"))
            .expect("the answer is said");
        assert_eq!(
            said.text,
            "Token saver: Deny. New chats have it; chats open now after Reload Window."
        );
        assert_eq!(said.tone, Tone::Ok);
        // a refusal that keeps the choice (the plugin step failed) shows it so,
        // in the error tone; one that names no mode leaves the pick as it was
        st.on_event(&event(
            Tag::Saver,
            json!({"outcome": "refused", "mode": "off", "plugin": "failed",
                   "error": "claude is not on PATH - your choice (off) is saved, and Check shows the difference"}),
        ));
        let rows = st.rows();
        assert_eq!(savers(&rows)[0], ("su-saver:off".to_string(), true));
        let said = rows
            .iter()
            .find(|r| r.text.starts_with("Not done:"))
            .unwrap();
        assert_eq!(said.tone, Tone::Error);
        st.on_event(&event(
            Tag::Saver,
            json!({"outcome": "refused", "error": "the choice was not saved: denied"}),
        ));
        assert_eq!(savers(&st.rows())[0], ("su-saver:off".to_string(), true));
    }

    #[test]
    fn an_answer_for_another_section_or_project_is_not_the_pages() {
        let mut st = setup_state("setup-stale");
        st.start();
        // two clicks before the first answer
        let a = st.pick("setup:skills");
        assert_eq!(asked(&a).len(), 1);
        st.on_event(&viewed(
            "plugins",
            None,
            json!([vrow("old", "", "user", "", "in effect", "")]),
        ));
        assert!(
            has_text(&st.rows(), "Looking..."),
            "the first answer is for a section no longer shown"
        );
        st.on_event(&viewed(
            "skills",
            None,
            json!([vrow("s", "", "user", "", "in effect", "")]),
        ));
        assert!(has_text(&st.rows(), "Skills"));
        assert!(!has_text(&st.rows(), "old"));
        assert!(rows_have(&st.rows(), "s"));
        // a project picked after the ask: the answer for none is not shown
        let fx = st.press("su-proj:C:\\work\\app");
        assert_eq!(
            asked(&fx),
            [("skills".to_string(), Some(PathBuf::from(r"C:\work\app")))]
        );
        st.on_event(&viewed(
            "skills",
            None,
            json!([vrow("s", "", "user", "", "in effect", "")]),
        ));
        assert!(has_text(&st.rows(), "Looking..."));
        st.on_event(&viewed(
            "skills",
            Some(r"C:\work\app"),
            json!([vrow("p", "", "project", "", "in effect", "")]),
        ));
        assert!(rows_have(&st.rows(), "p"));
        // a refusal for the first ask, with a second out, is not shown
        let mut st = setup_state("setup-stale-refusal");
        st.start();
        st.pick("setup:mcp");
        st.on_event(&event(
            Tag::SetupView,
            json!({"outcome": "refused", "error": "early"}),
        ));
        assert!(!has_text(&st.rows(), "early"));
    }

    fn rows_have(rows: &[Row], name: &str) -> bool {
        rows.iter().any(|r| r.kind == Kind::Text && r.text == name)
    }

    #[test]
    fn the_project_dropdown_lists_no_project_then_the_chats_folders() {
        let mut st = setup_state("setup-projects");
        st.start();
        st.on_event(&event(
            Tag::SetupProjects,
            json!({"outcome": "projects", "list": [r"C:\work\app", r"D:\x"]}),
        ));
        let rows = st.rows();
        let project = row(&rows, "su-proj");
        assert!(project.wide && !project.multi);
        assert_eq!(
            project
                .choices
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            ["su-proj:", r"su-proj:C:\work\app", r"su-proj:D:\x"]
        );
        // each says its folder's name and then its path, the whole path the tip
        assert_eq!(
            project
                .choices
                .iter()
                .map(|c| (c.text.as_str(), c.tip.as_str()))
                .collect::<Vec<_>>(),
            [
                (setup::NO_PROJECT, ""),
                (r"app  C:\work\app", r"C:\work\app"),
                (r"x  D:\x", r"D:\x"),
            ]
        );
        assert_eq!(
            (project.text.as_str(), project.shown(), project.tip.as_str()),
            ("Project", setup::NO_PROJECT, "")
        );
        // a pick names the project and asks again with it
        let fx = st.press(r"su-proj:D:\x");
        assert_eq!(
            asked(&fx),
            [("plugins".to_string(), Some(PathBuf::from(r"D:\x")))]
        );
        assert_eq!(row(&st.rows(), "su-proj").shown(), r"x  D:\x");
        // none again
        let fx = st.press("su-proj:");
        assert_eq!(asked(&fx), [("plugins".to_string(), None)]);
        // no list yet: none to pick, and nothing is said of it
        let mut st = setup_state("setup-no-projects");
        st.start();
        let rows = st.rows();
        let project = row(&rows, "su-proj");
        assert_eq!((project.choices.len(), project.tip.as_str()), (1, ""));
        // answered and empty: then the label says so
        st.on_event(&event(
            Tag::SetupProjects,
            json!({"outcome": "projects", "list": []}),
        ));
        let rows = st.rows();
        let project = row(&rows, "su-proj");
        assert!(project.tip.contains("No chat has named a project folder"));
    }

    #[test]
    fn details_show_the_plugins_text_in_place_of_the_rows_until_back() {
        let mut st = setup_state("setup-details");
        st.start();
        st.on_event(&viewed(
            "plugins",
            None,
            json!([vrow("a@m", "enabled", "user", "", "in effect", "")]),
        ));
        // a name the view does not show is not asked
        assert!(st.press("su-details:b@m").is_empty());
        let fx = st.press("su-details:a@m");
        assert!(matches!(jobs(&fx).as_slice(), [Job::SetupDetails(n)] if n == "a@m"));
        assert!(st.status.contains("details"));
        st.on_event(&event(
            Tag::SetupDetails,
            json!({"outcome": "details", "name": "a@m", "text": "a\n\nTokens: 120\n"}),
        ));
        assert!(st.status.is_empty());
        let rows = st.rows();
        assert_eq!(rows[0].text, "Details: a@m");
        assert_eq!(
            texts(&rows)
                .iter()
                .filter(|t| !t.is_empty())
                .cloned()
                .collect::<Vec<_>>(),
            ["Details: a@m", "a", "Tokens: 120", "Back"]
        );
        assert!(st.press("su-back").is_empty());
        assert!(has_text(&st.rows(), "a@m  -  enabled"));
        // claude says no: the page says so under the rows
        st.press("su-details:a@m");
        st.on_event(&event(
            Tag::SetupDetails,
            json!({"outcome": "refused", "error": "claude was not found on PATH"}),
        ));
        assert!(
            st.rows()
                .iter()
                .any(|r| r.text == "claude was not found on PATH" && r.tone == Tone::Error)
        );
        // a section change leaves the details
        st.press("su-details:a@m");
        st.on_event(&event(
            Tag::SetupDetails,
            json!({"outcome": "details", "text": "x"}),
        ));
        st.pick("setup:skills");
        assert!(st.setup.details.is_none());
    }

    #[test]
    fn a_details_answer_that_comes_after_the_page_moved_on_is_not_shown() {
        let plugins = || {
            viewed(
                "plugins",
                None,
                json!([vrow("a@m", "enabled", "user", "", "in effect", "")]),
            )
        };
        let answer = |text: &str| {
            event(
                Tag::SetupDetails,
                json!({"outcome": "details", "name": "a@m", "text": text}),
            )
        };
        // a section picked before the answer
        let mut st = setup_state("setup-details-late-section");
        st.start();
        st.on_event(&plugins());
        st.press("su-details:a@m");
        st.pick("setup:skills");
        st.on_event(&viewed(
            "skills",
            None,
            json!([vrow("s", "", "user", "", "in effect", "")]),
        ));
        st.on_event(&answer("late"));
        assert!(st.setup.details.is_none());
        assert!(rows_have(&st.rows(), "s"), "the skills stay");
        // a project picked before the answer, and a late refusal
        let mut st = setup_state("setup-details-late-project");
        st.start();
        st.on_event(&plugins());
        st.press("su-details:a@m");
        st.press(r"su-proj:C:\work\app");
        st.on_event(&event(
            Tag::SetupDetails,
            json!({"outcome": "refused", "error": "too late"}),
        ));
        assert!(!has_text(&st.rows(), "too late"));
        st.on_event(&answer("late"));
        assert!(st.setup.details.is_none());
        // Read again does the same
        let mut st = setup_state("setup-details-late-again");
        st.start();
        st.on_event(&plugins());
        st.press("su-details:a@m");
        st.press("su-again");
        st.on_event(&answer("late"));
        assert!(st.setup.details.is_none());
        // a second press while one is out asks nothing: the answer is the first's
        let mut st = setup_state("setup-details-twice");
        st.start();
        st.on_event(&viewed(
            "plugins",
            None,
            json!([
                vrow("a@m", "enabled", "user", "", "in effect", ""),
                vrow("b@m", "enabled", "user", "", "in effect", ""),
            ]),
        ));
        assert_eq!(st.press("su-details:a@m").len(), 1);
        assert!(st.press("su-details:b@m").is_empty());
        st.on_event(&answer("a's text"));
        assert_eq!(st.setup.details.as_ref().unwrap().name, "a@m");
        // and once answered, the next press asks again
        st.press("su-back");
        assert_eq!(st.press("su-details:b@m").len(), 1);
    }

    #[test]
    fn a_file_opens_in_code_or_through_the_window_and_only_a_file_the_view_shows() {
        let mut st = setup_state("setup-open-file");
        st.start();
        st.pick("setup:files");
        let md = r"C:\u\.claude\CLAUDE.md";
        st.on_event(&viewed(
            "files",
            None,
            json!([vrow("CLAUDE.md", "3 lines", "user", md, "in effect", "")]),
        ));
        let rows = st.rows();
        let open = act(&rows, &format!("su-open:{md}")).expect("the icon");
        assert_eq!((open.icon, open.tip.as_str()), ("open", "Open in VS Code"));
        // a path the view does not show is not opened
        assert!(st.press(r"su-open:C:\Windows\notepad.exe").is_empty());
        let fx = st.press(&format!("su-open:{md}"));
        assert!(matches!(jobs(&fx).as_slice(), [Job::OpenFile(p)] if p == Path::new(md)));
        // code took it
        let fx = st.on_event(&event(
            Tag::SetupOpen,
            json!({"outcome": "opened", "how": "code", "file": md}),
        ));
        assert!(fx.is_empty());
        assert_eq!(st.status, "Opened in VS Code.");
        // no code: the window opens it itself
        st.press(&format!("su-open:{md}"));
        let fx = st.on_event(&event(
            Tag::SetupOpen,
            json!({"outcome": "shell", "file": md}),
        ));
        assert!(matches!(fx.as_slice(), [Effect::OpenFile(p)] if p == Path::new(md)));
        // the file is gone
        st.press(&format!("su-open:{md}"));
        st.on_event(&event(
            Tag::SetupOpen,
            json!({"outcome": "refused", "error": "that file is not there any more"}),
        ));
        assert!(has_text(&st.rows(), "that file is not there any more"));
        // an Open is only on the files section
        st.pick("setup:plugins");
        st.on_event(&viewed(
            "plugins",
            None,
            json!([vrow("a", "", "user", md, "in effect", "")]),
        ));
        assert!(
            st.rows()
                .iter()
                .flat_map(|r| &r.acts)
                .all(|a| !a.id.starts_with("su-open:"))
        );
    }

    // ---- the switches of the Setup page (step 7.2) ---------------------------

    /// A view row with a switch: kind, name and whether it is on.
    fn swrow(name: &str, state: &str, kind: &str, on: bool) -> Value {
        let mut v = vrow(name, "", "user", r"C:\u\settings.json", state, "");
        v["switch"] = json!({"kind": kind, "name": name, "on": on});
        v
    }

    /// A Setup page on its plugins section, showing a switchable plugin on, one
    /// off and one that cannot be switched.
    fn switch_state(name: &str) -> State {
        let mut st = setup_state(name);
        st.start();
        st.on_event(&viewed(
            "plugins",
            None,
            json!([
                swrow("a@m", "in effect", "plugin", true),
                swrow("b@m", "in effect", "plugin", false),
                vrow("c@m", "enabled", "project", "", "in effect", ""),
            ]),
        ));
        st
    }

    fn plan_of(kind: &str, name: &str, on: bool, writes: u64) -> Event {
        event(
            Tag::SwitchPlan,
            json!({"outcome": "plan", "op": "switch", "planId": "0123456789abcdef", "kind": kind,
                   "name": name, "state": if on { "on" } else { "off" }, "scope": "user",
                   "rows": [{"action": "run", "what": "claude plugin disable a@m --scope user"}],
                   "writes": writes, "say": "New chats have it; chats open now after Reload Window."}),
        )
    }

    #[test]
    fn a_row_that_can_be_switched_is_a_tick_and_the_others_are_not() {
        let st = switch_state("switch-rows");
        let rows = st.rows();
        let ticks: Vec<_> = rows
            .iter()
            .filter(|r| r.kind == Kind::Tick)
            .map(|r| (r.id.as_str(), r.on, r.write, r.enabled))
            .collect();
        assert_eq!(
            ticks,
            [
                ("su-sw:0", true, true, true),
                ("su-sw:1", false, true, true)
            ]
        );
        assert_eq!(
            row(&rows, "su-sw:0").detail,
            "user",
            "the scope at its right"
        );
        // the project's plugin has no tick: a plain row
        assert!(
            rows.iter()
                .any(|r| r.kind == Kind::Text && r.text == "c@m  -  enabled")
        );
        // the words of what a switch reaches are the section head's tip
        assert!(switch_line(&rows));
        assert!(setup::SWITCH_LINE.contains("new chats"));
        assert!(setup::SWITCH_LINE.contains("Reload Window"));
        // a section with no switches does not say it
        let mut st = setup_state("switch-line");
        st.start();
        st.pick("setup:files");
        assert!(!switch_line(&st.rows()));
        // while a write runs a switch tick is grey
        let mut st = switch_state("switch-grey");
        st.writing = true;
        assert!(
            st.rows()
                .iter()
                .filter(|r| r.kind == Kind::Tick)
                .all(|r| !r.enabled)
        );
    }

    #[test]
    fn a_tick_asks_for_the_plan_and_writes_nothing_until_the_button_runs_that_plan() {
        let mut st = switch_state("switch-flow");
        // the tick of a plugin that is on says off
        let fx = st.tick("su-sw:0", false);
        match jobs(&fx).as_slice() {
            [Job::SwitchPlan(p)] => assert_eq!(
                (p.kind.as_str(), p.name.as_str(), p.on),
                ("plugin", "a@m", false)
            ),
            other => panic!("{other:?}"),
        }
        assert!(!st.writing, "a plan writes nothing");
        assert!(has_text(&st.rows(), "Switch a@m off"));
        assert!(has_text(
            &st.rows(),
            "Looking at what the switch would do..."
        ));
        // the plan comes: what it does, the words for chats, its button
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        let rows = st.rows();
        assert!(has_text(
            &rows,
            "runs: claude plugin disable a@m --scope user"
        ));
        assert!(has_text(
            &rows,
            "New chats have it; chats open now after Reload Window."
        ));
        let run = row(&rows, "su-sw-run");
        assert_eq!(run.text, "Switch off");
        assert!(run.enabled && run.write);
        assert!(act(&rows, "su-sw-cancel").unwrap().enabled);
        // the button runs the plan it was shown, and the window writes meanwhile
        let fx = st.press("su-sw-run");
        match jobs(&fx).as_slice() {
            [Job::SwitchRun { pick, plan_id }] => {
                assert_eq!((pick.name.as_str(), pick.on), ("a@m", false));
                assert_eq!(plan_id, "0123456789abcdef");
            }
            other => panic!("{other:?}"),
        }
        assert!(st.writing);
        assert!(!row(&st.rows(), "su-sw-run").enabled);
        // no second run, no new tick, no cancel while it runs
        assert!(st.press("su-sw-run").is_empty());
        assert!(st.tick("su-sw:1", true).is_empty());
        assert!(!act(&st.rows(), "su-sw-cancel").unwrap().enabled);
        st.press("su-sw-cancel");
        assert!(has_text(&st.rows(), "Switch a@m off"));
        // the answer: said, written down as done, the view asked for again
        let fx = st.on_event(&event(
            Tag::SwitchRun,
            json!({"outcome": "switched", "kind": "plugin", "name": "a@m", "state": "off",
                   "scope": "user", "changed": true,
                   "say": "New chats have it; chats open now after Reload Window."}),
        ));
        assert!(!st.writing);
        assert_eq!(asked(&fx), [("plugins".to_string(), None)]);
        let rows = st.rows();
        let said = rows
            .iter()
            .find(|r| r.text.starts_with("a@m is switched off."))
            .expect("the answer is said");
        assert_eq!(
            (said.text.as_str(), said.tone),
            (
                "a@m is switched off. New chats have it; chats open now after Reload Window.",
                Tone::Ok
            )
        );
        assert!(rows.iter().all(|r| r.id != "su-sw-run"), "the plan is gone");
        // the words stay until the page is asked for again
        st.on_event(&viewed(
            "plugins",
            None,
            json!([swrow("a@m", "in effect", "plugin", false)]),
        ));
        assert!(has_text(
            &st.rows(),
            "a@m is switched off. New chats have it; chats open now after Reload Window."
        ));
        st.press("su-again");
        assert!(!rows_have(&st.rows(), "a@m is switched off."));
    }

    #[test]
    fn a_tick_is_dropped_for_a_row_that_is_not_shown_not_switchable_or_so_already() {
        let mut st = switch_state("switch-dropped");
        // no such place, a place that is no number, a row with no switch
        assert!(st.tick("su-sw:9", true).is_empty());
        assert!(st.tick("su-sw:x", true).is_empty());
        assert!(st.tick("su-sw:2", false).is_empty());
        // on or off already
        assert!(st.tick("su-sw:0", true).is_empty());
        assert!(st.tick("su-sw:1", false).is_empty());
        // while a write runs
        st.writing = true;
        assert!(st.tick("su-sw:0", false).is_empty());
        st.writing = false;
        // while a plan is being made, a second tick asks nothing
        assert_eq!(st.tick("su-sw:0", false).len(), 1);
        assert!(st.tick("su-sw:1", true).is_empty());
        // a shown plan is replaced by a tick of another row
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        let fx = st.tick("su-sw:1", true);
        assert!(matches!(jobs(&fx).as_slice(), [Job::SwitchPlan(p)] if p.name == "b@m" && p.on));
        assert!(has_text(&st.rows(), "Switch b@m on"));
        // nothing to write: the button is off, and a press runs nothing
        st.on_event(&plan_of("plugin", "b@m", true, 0));
        assert!(!row(&st.rows(), "su-sw-run").enabled);
        assert!(st.press("su-sw-run").is_empty());
        assert!(!st.writing);
        // Cancel clears the plan
        st.press("su-sw-cancel");
        assert!(st.rows().iter().all(|r| r.id != "su-sw-run"));
        assert!(act(&st.rows(), "su-sw-cancel").is_none());
        // a press with no plan asks nothing
        assert!(st.press("su-sw-run").is_empty());
    }

    #[test]
    fn a_plan_that_comes_after_the_page_moved_on_is_not_shown() {
        // a section picked before the plan came
        let mut st = switch_state("switch-late-section");
        st.tick("su-sw:0", false);
        st.pick("setup:hooks");
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        assert!(st.rows().iter().all(|r| r.id != "su-sw-run"));
        assert!(!has_text(&st.rows(), "Switch a@m off"));
        // the next tick is its own: the first plan's answer is not taken for it
        let mut st = switch_state("switch-late-tick");
        st.tick("su-sw:0", false);
        st.press("su-again");
        st.on_event(&viewed(
            "plugins",
            None,
            json!([
                swrow("a@m", "in effect", "plugin", true),
                swrow("b@m", "in effect", "plugin", false)
            ]),
        ));
        st.tick("su-sw:1", true);
        // the first answer arrives first, and is not the second's
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        assert!(st.rows().iter().all(|r| r.id != "su-sw-run"));
        st.on_event(&plan_of("plugin", "b@m", true, 1));
        assert!(has_text(&st.rows(), "Switch b@m on"));
        assert_eq!(row(&st.rows(), "su-sw-run").text, "Switch on");
        // a section change while a switch runs leaves the plan and still takes the answer
        st.press("su-sw-run");
        st.pick("setup:skills");
        assert!(has_text(&st.rows(), "Switch b@m on"));
        let fx = st.on_event(&event(
            Tag::SwitchRun,
            json!({"outcome": "switched", "changed": true, "say": "S."}),
        ));
        assert!(!st.writing);
        assert_eq!(asked(&fx).len(), 1);
        assert!(has_text(&st.rows(), "b@m is switched on. S."));
    }

    #[test]
    fn a_refusal_a_changed_plan_and_a_failed_switch_are_said_in_the_error_tone() {
        // the plan itself is refused
        let mut st = switch_state("switch-refused");
        st.tick("su-sw:0", false);
        st.on_event(&event(
            Tag::SwitchPlan,
            json!({"outcome": "refused", "error": "claude was not found on PATH"}),
        ));
        let rows = st.rows();
        assert!(
            rows.iter()
                .any(|r| r.text == "claude was not found on PATH" && r.tone == Tone::Error)
        );
        assert!(rows.iter().all(|r| r.id != "su-sw-run"));
        // the run says the setup changed: the plan is made again, and shown anew
        st.tick("su-sw:0", false);
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        st.press("su-sw-run");
        let fx = st.on_event(&event(
            Tag::SwitchRun,
            json!({"outcome": "changed", "error": "the setup changed since it was shown; look again"}),
        ));
        assert!(!st.writing);
        assert!(matches!(jobs(&fx).as_slice(), [Job::SwitchPlan(p)] if p.name == "a@m" && !p.on));
        let rows = st.rows();
        assert!(
            rows.iter()
                .any(|r| r.text.starts_with("the setup changed") && r.tone == Tone::Error)
        );
        assert!(has_text(&rows, "Looking at what the switch would do..."));
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        assert!(row(&st.rows(), "su-sw-run").enabled);
        // claude failed: said, and the view is read again to show what is
        st.press("su-sw-run");
        let fx = st.on_event(&event(
            Tag::SwitchRun,
            json!({"outcome": "refused", "error": "a@m was not switched off: Plugin is managed by policy"}),
        ));
        assert_eq!(asked(&fx).len(), 1);
        assert!(!st.writing);
        assert!(
            st.rows()
                .iter()
                .any(|r| r.text.ends_with("managed by policy") && r.tone == Tone::Error)
        );
        // nothing to do says so as the plan said it
        st.on_event(&viewed(
            "plugins",
            None,
            json!([swrow("a@m", "in effect", "plugin", true)]),
        ));
        st.tick("su-sw:0", false);
        st.on_event(&plan_of("plugin", "a@m", false, 1));
        st.press("su-sw-run");
        st.on_event(&event(
            Tag::SwitchRun,
            json!({"outcome": "switched", "changed": false, "say": "a@m is disabled already."}),
        ));
        assert!(has_text(&st.rows(), "a@m is disabled already."));
    }

    #[test]
    fn a_hook_row_is_ticked_by_its_place_and_its_key_goes_to_the_job() {
        let mut st = setup_state("switch-hook");
        st.start();
        st.pick("setup:hooks");
        let mut off = swrow("Stop", "off", "hook", false);
        off["switch"]["name"] = json!("key:0011223344556677");
        st.on_event(&viewed(
            "hooks",
            None,
            json!([vrow("Stop", "run", "managed", "", "in effect", ""), off]),
        ));
        let fx = st.tick("su-sw:1", true);
        match jobs(&fx).as_slice() {
            [Job::SwitchPlan(p)] => assert_eq!(
                (p.kind.as_str(), p.name.as_str(), p.on),
                ("hook", "key:0011223344556677", true)
            ),
            other => panic!("{other:?}"),
        }
        assert!(has_text(&st.rows(), "Switch Stop on"));
        assert!(switch_line(&st.rows()));
    }

    /// Every state but *in effect* keeps its words, with no mark beside them.
    #[test]
    fn a_setup_rows_state_is_said_in_words_alone() {
        let mut st = setup_state("setup-states");
        st.start();
        st.pick("setup:hooks");
        let states = [
            "off",
            "silenced by policy",
            "deny wins",
            "overridden by managed",
            "in effect",
        ];
        let rows: Vec<Value> = states
            .iter()
            .map(|state| vrow(state, "", "user", "", state, ""))
            .collect();
        st.on_event(&viewed("hooks", None, Value::Array(rows)));
        let rows = st.rows();
        for state in states {
            let r = rows.iter().find(|r| r.text == state).unwrap();
            let said = match state {
                "in effect" => "user".to_string(),
                _ => format!("user, {state}"),
            };
            assert_eq!(
                (r.detail.as_str(), r.icon, &r.sign),
                (said.as_str(), "", &None)
            );
        }
    }

    fn switch_line(rows: &[Row]) -> bool {
        rows.iter()
            .any(|r| r.kind == Kind::Head && r.tip == setup::SWITCH_LINE)
    }
}
