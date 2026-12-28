// The Setup page (docs/maintenance-spec.md 3.4.2 and 7.2), pure like the pages
// beside it: Claude Code's setup one section at a time (plugins, skills,
// hooks, MCP servers, permissions, VS Code, files), each row with its scope,
// its state and the file it comes from, for no project or for one of the
// folders the chats name. A child of pages.rs, like check.rs.
//
// The section, the project and the token saver are dropdowns on top; a
// section is also reached by its deep word (`setup:<section>`). A plugin's row
// has a **Details** icon (`claude plugin details`, its text shown in place of
// the rows until Back), a file's an **Open** one (VS Code, else the shell).
// The page writes two things: the token saver's dropdown (spec 3.4.2), whose
// job `hook saver <mode>` writes the choice and puts the plugin as it says,
// and a tick on a user plugin, MCP server or hook (spec 12.7, step 7.2), which
// asks for the switch's plan first and shows it with a button that runs that
// plan and no other; while a write runs both are grey like any writing button.
// The view's other rows write nothing.
//
// The view is asked for when the page is first shown, and again when the
// section or the project changes or the **Read again** icon is pressed; an answer is
// the page's only when it is for the section and project now asked, so a quick
// click through two sections never shows the first one's rows under the second.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Choice, Effect, Event, Job, Kind, Pick, Row, Tag, Tone, list, n, plural, s};
use crate::maint::hook::saver;
use crate::maint::setup::view;

/// What the Show dropdown's label says of the page.
pub const LINE: &str = "What Claude Code has set up on this PC, and where each part comes from. A row with a tick can be switched; the rest change nothing.";
/// What the sections that have switches say of them.
pub const SWITCH_LINE: &str = "Ticked is on. A tick shows what the switch would do first; it applies to new chats, and open ones after Reload Window.";
/// What the token saver's dropdown says of itself.
pub const SAVER_LINE: &str = "Steers every wait a chat would make into a background one.";
/// What a page without a project says.
pub const NO_PROJECT: &str = "none (user and managed only)";

/// Each section's id, as the setup view names it, and its name on the page.
pub const SECTIONS: [(&str, &str); 7] = [
    ("plugins", "Plugins"),
    ("skills", "Skills"),
    ("hooks", "Hooks"),
    ("mcp", "MCP servers"),
    ("permissions", "Permissions"),
    ("vscode", "VS Code"),
    ("files", "Files"),
];

/// A switch the user ticked: what was picked, the row's name for the words, its
/// plan once it has come, and whether that plan was told to run.
#[derive(Debug)]
pub struct Switching {
    pub pick: Pick,
    pub label: String,
    pub plan: Option<Value>,
    running: bool,
}

/// The text `claude plugin details` gave for a plugin.
#[derive(Debug)]
pub struct Details {
    pub name: String,
    pub text: String,
}

#[derive(Debug)]
pub struct Setup {
    pub section: &'static str,
    pub project: Option<PathBuf>,
    /// the project folders the chats name, once asked for
    pub projects: Vec<String>,
    projects_asked: bool,
    /// the list has come, so an empty one says there is none
    projects_listed: bool,
    /// the view of the section and project now asked, when it has come
    pub shown: Option<Value>,
    /// views asked for and not answered yet
    out: u32,
    pub error: Option<String>,
    /// a details or an open that did not work
    pub said: Option<String>,
    pub details: Option<Details>,
    /// the plugin whose details were asked for
    detailing: Option<String>,
    /// the file asked to open, which the window opens itself when `code` is not found
    opening: Option<PathBuf>,
    managed: PathBuf,
    /// the token saver's mode as the choices say it: off, warn or deny
    pub saver: String,
    /// what the last switch said, and whether it was a refusal
    saver_said: Option<(String, bool)>,
    /// the switch ticked, being planned, shown or run
    pub switching: Option<Switching>,
    /// plans asked for and not answered yet
    plans_out: u32,
    /// what the last switch said, and whether it was a refusal
    switch_said: Option<(String, bool)>,
}

impl Setup {
    /// `managed` is where the managed policy files are read from.
    pub fn new(managed: PathBuf, saver: &str) -> Setup {
        Setup {
            section: SECTIONS[0].0,
            project: None,
            projects: Vec::new(),
            projects_asked: false,
            projects_listed: false,
            shown: None,
            out: 0,
            error: None,
            said: None,
            details: None,
            detailing: None,
            opening: None,
            managed,
            saver: mode_of(saver).to_string(),
            saver_said: None,
            switching: None,
            plans_out: 0,
            switch_said: None,
        }
    }

    /// The first showing of the page asks for what it holds; later ones only
    /// what was dropped.
    pub fn want(&mut self) -> Vec<Effect> {
        let mut fx = Vec::new();
        if !self.projects_asked {
            self.projects_asked = true;
            fx.push(Effect::Job(Job::SetupProjects));
        }
        if self.shown.is_none() && self.error.is_none() && self.out == 0 {
            fx.push(self.ask());
        }
        fx
    }

    fn ask(&mut self) -> Effect {
        self.out += 1;
        Effect::Job(Job::SetupView(view::Opts {
            section: self.section.to_string(),
            project: self.project.clone(),
            managed: self.managed.clone(),
        }))
    }

    /// What was shown is dropped, and the view asked for again.
    fn again(&mut self) -> Vec<Effect> {
        self.shown = None;
        self.error = None;
        self.said = None;
        self.details = None;
        // a details answer still on its way is for a page that is gone
        self.detailing = None;
        // a switch that runs is answered whatever the page shows meanwhile
        if !self.switching.as_ref().is_some_and(|w| w.running) {
            self.switching = None;
            self.switch_said = None;
        }
        vec![self.ask()]
    }

    /// Shows a section; an id that is none is nothing. The same section shown again keeps what it has.
    pub fn section(&mut self, id: &str) -> Vec<Effect> {
        let Some(&(sec, _)) = SECTIONS.iter().find(|(i, _)| *i == id) else {
            return Vec::new();
        };
        if sec == self.section {
            self.details = None;
            self.detailing = None;
            return self.want();
        }
        self.section = sec;
        self.again()
    }

    // ---- what the user does ----------------------------------------------

    /// A press of this page's buttons, icons and dropdown picks; None for an
    /// id that is not its own.
    /// `status` is the window's status line.
    pub fn press(&mut self, id: &str, writing: bool, status: &mut String) -> Option<Vec<Effect>> {
        let id = id.strip_prefix("su-")?;
        Some(match id {
            "sw-run" => {
                let Some(w) = self.switching.as_mut() else {
                    return Some(Vec::new());
                };
                let Some(plan) = w.plan.as_ref().filter(|p| n(p, "writes") > 0) else {
                    return Some(Vec::new());
                };
                if writing || w.running {
                    return Some(Vec::new());
                }
                let plan_id = s(plan, "planId").to_string();
                w.running = true;
                *status = "Switching...".into();
                vec![Effect::Job(Job::SwitchRun {
                    pick: w.pick.clone(),
                    plan_id,
                })]
            }
            "sw-cancel" => {
                if !self.switching.as_ref().is_some_and(|w| w.running) {
                    self.switching = None;
                    self.switch_said = None;
                }
                Vec::new()
            }
            "again" => {
                self.projects_asked = true;
                let mut fx = vec![Effect::Job(Job::SetupProjects)];
                fx.extend(self.again());
                fx
            }
            "back" => {
                self.details = None;
                Vec::new()
            }
            _ => {
                if let Some(section) = id.strip_prefix("sec:") {
                    self.section(section)
                } else if let Some(mode) = id.strip_prefix("saver:") {
                    // a write: dropped while one runs
                    if writing || !saver::CHOICES.iter().any(|(k, _, _)| *k == mode) {
                        return Some(Vec::new());
                    }
                    self.saver_said = None;
                    vec![Effect::Job(Job::Saver(mode.to_string()))]
                } else if let Some(path) = id.strip_prefix("proj:") {
                    self.project = (!path.is_empty()).then(|| PathBuf::from(path));
                    self.again()
                } else if let Some(name) = id.strip_prefix("details:") {
                    // only a plugin the view shows, and one ask at a time: the
                    // answer is the one asked for
                    if self.detailing.is_some()
                        || !self.rows_of("plugins", |r| s(r, "name") == name)
                    {
                        return Some(Vec::new());
                    }
                    self.said = None;
                    self.detailing = Some(name.to_string());
                    *status = "Asking Claude Code for the plugin's details...".into();
                    vec![Effect::Job(Job::SetupDetails(name.to_string()))]
                } else if let Some(file) = id.strip_prefix("open:") {
                    // only a file the view shows
                    if !self.rows_of("files", |r| s(r, "from") == file) {
                        return Some(Vec::new());
                    }
                    self.said = None;
                    self.opening = Some(PathBuf::from(file));
                    vec![Effect::Job(Job::OpenFile(PathBuf::from(file)))]
                } else {
                    Vec::new()
                }
            }
        })
    }

    /// A tick of a row that can be switched; None for an id that is not its
    /// own.
    pub fn tick(&mut self, id: &str, on: bool, writing: bool) -> Option<Vec<Effect>> {
        let at = id.strip_prefix("su-sw:")?;
        Some(self.ticked(at, on, writing))
    }

    /// A tick of a row that can be switched (`su-sw:<its place in the view>`):
    /// its plan is asked for, nothing is written. Dropped while a write runs,
    /// while a plan is being made or run, and for a row the view in hand does
    /// not show or one that is in the state ticked already.
    fn ticked(&mut self, at: &str, on: bool, writing: bool) -> Vec<Effect> {
        if writing
            || self
                .switching
                .as_ref()
                .is_some_and(|w| w.running || w.plan.is_none())
        {
            return Vec::new();
        }
        let Some(row) = at
            .parse::<usize>()
            .ok()
            .and_then(|i| self.shown.as_ref().and_then(|v| list(v, "rows").get(i)))
        else {
            return Vec::new();
        };
        let Some(sw) = row.get("switch") else {
            return Vec::new();
        };
        let (kind, name) = (s(sw, "kind"), s(sw, "name"));
        if kind.is_empty() || name.is_empty() || sw["on"].as_bool() == Some(on) {
            return Vec::new();
        }
        let pick = Pick {
            kind: kind.to_string(),
            name: name.to_string(),
            on,
        };
        self.switch_said = None;
        self.plans_out += 1;
        self.switching = Some(Switching {
            pick: pick.clone(),
            label: s(row, "name").to_string(),
            plan: None,
            running: false,
        });
        vec![Effect::Job(Job::SwitchPlan(pick))]
    }

    /// Whether the view shown is `section`'s and one of its rows is as `is`.
    fn rows_of(&self, section: &str, is: impl Fn(&Value) -> bool) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|v| s(v, "section") == section && list(v, "rows").iter().any(is))
    }

    // ---- what the worker says --------------------------------------------

    pub fn on_event(&mut self, ev: &Event, status: &mut String) -> Vec<Effect> {
        let line = &ev.line;
        let outcome = s(line, "outcome");
        let error = s(line, "error").to_string();
        let mut fx = Vec::new();
        match ev.tag {
            Tag::SetupProjects => {
                if outcome == "projects" {
                    self.projects_listed = true;
                    self.projects = list(line, "list")
                        .iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect();
                }
            }
            Tag::SetupView => {
                self.out = self.out.saturating_sub(1);
                let project = line.get("project").and_then(Value::as_str);
                let mine = s(line, "section") == self.section
                    && project == self.project.as_ref().and_then(|p| p.to_str());
                match outcome {
                    "view" if mine => {
                        self.shown = Some(line.clone());
                        self.error = None;
                    }
                    "view" => {}
                    // a refusal says no section: it is the page's only when the
                    // last one asked for has come
                    _ if self.out == 0 => {
                        self.shown = None;
                        self.error = Some(error);
                    }
                    _ => {}
                }
            }
            Tag::SetupDetails => {
                // an answer the page no longer waits for (the section or the
                // project changed, or Read again was pressed) is dropped
                let Some(name) = self.detailing.take() else {
                    return fx;
                };
                if outcome == "details" {
                    self.details = Some(Details {
                        name,
                        text: s(line, "text").to_string(),
                    });
                    self.said = None;
                } else {
                    self.said = Some(error);
                }
            }
            Tag::SetupOpen => match outcome {
                "opened" => *status = "Opened in VS Code.".into(),
                // no `code` to take it: the shell's own open
                "shell" => {
                    if let Some(f) = self.opening.take() {
                        fx.push(Effect::OpenFile(f));
                    }
                }
                _ => {
                    self.opening = None;
                    self.said = Some(error);
                }
            },
            Tag::Saver => {
                // the choice is kept in a refusal that names the mode: only the
                // plugin step failed
                if let Some(m) = line.get("mode").and_then(Value::as_str) {
                    self.saver = mode_of(m).to_string();
                }
                self.saver_said = Some((saver::words(line), outcome != "saver"));
            }
            Tag::SwitchPlan => {
                self.plans_out = self.plans_out.saturating_sub(1);
                // an answer for a page that has moved on, or one a newer ask follows
                if self.plans_out > 0 {
                    return fx;
                }
                let Some(w) = self
                    .switching
                    .as_mut()
                    .filter(|w| w.plan.is_none() && !w.running)
                else {
                    return fx;
                };
                if outcome == "plan" {
                    w.plan = Some(line.clone());
                } else {
                    self.switching = None;
                    self.switch_said = Some((error, true));
                }
            }
            Tag::SwitchRun => {
                let Some(w) = self.switching.take() else {
                    return fx;
                };
                let state = if w.pick.on { "on" } else { "off" };
                match outcome {
                    "switched" => {
                        // what the page shows is not what is now
                        fx.extend(self.again());
                        self.switch_said = Some((
                            if line["changed"].as_bool() == Some(true) {
                                format!("{} is switched {state}. {}", w.label, s(line, "say"))
                            } else {
                                s(line, "say").to_string()
                            },
                            false,
                        ));
                    }
                    "changed" => {
                        // what was shown is not what would be done: look again
                        self.plans_out += 1;
                        fx.push(Effect::Job(Job::SwitchPlan(w.pick.clone())));
                        self.switch_said = Some((error, true));
                        self.switching = Some(Switching {
                            plan: None,
                            running: false,
                            ..w
                        });
                    }
                    _ => {
                        fx.extend(self.again());
                        self.switch_said = Some((error, true));
                    }
                }
            }
            _ => {}
        }
        fx
    }

    // ---- the page's rows ---------------------------------------------------

    pub fn rows(&self) -> Vec<Row> {
        if let Some(d) = &self.details {
            return details_rows(d);
        }
        let label = SECTIONS
            .iter()
            .find(|(i, _)| *i == self.section)
            .map_or("", |(_, l)| l);
        let mut r = vec![self.show_row(), self.project_row(), self.saver_row()];
        if let Some((words, refused)) = &self.saver_said {
            r.push(Row::text(words).tone(if *refused { Tone::Error } else { Tone::Ok }));
        }
        r.push(Row::gap());
        let mut head =
            Row::head(label).with_act("su-again", "refresh", "Read again", self.out == 0);
        if matches!(self.section, "plugins" | "hooks" | "mcp") {
            head = head.tip(SWITCH_LINE);
        }
        r.push(head);
        if let Some(w) = &self.switching {
            r.extend(switch_rows(w));
        }
        if let Some((words, refused)) = &self.switch_said {
            r.push(Row::text(words).tone(if *refused { Tone::Error } else { Tone::Ok }));
        }
        match (&self.shown, &self.error) {
            (_, Some(e)) => r.push(Row::text(e).tone(Tone::Error)),
            (None, None) => r.push(Row::dim("Looking...")),
            (Some(v), None) => r.extend(view_rows(v)),
        }
        if let Some(said) = &self.said {
            r.push(Row::text(said).tone(Tone::Error));
        }
        r
    }

    fn show_row(&self) -> Row {
        let choices = SECTIONS
            .iter()
            .map(|(id, label)| Choice {
                id: format!("su-sec:{id}"),
                text: label.to_string(),
                on: *id == self.section,
                ..Choice::default()
            })
            .collect();
        dropdown("su-sec", "Show", choices).tip(LINE)
    }

    /// No project first, then the folders the chats name; the one in use stays
    /// listed while the folders are still on their way.
    fn project_row(&self) -> Row {
        let on = self
            .project
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let of = |path: &str, words: String| Choice {
            id: format!("su-proj:{path}"),
            text: words,
            tip: path.to_string(),
            on: on.as_deref().unwrap_or("") == path,
            ..Choice::default()
        };
        // a folder's name first, which is what tells two of them apart
        let named = |p: &str| {
            let words = match Path::new(p).file_name() {
                Some(name) => format!("{}  {p}", name.to_string_lossy()),
                None => p.to_string(),
            };
            of(p, words)
        };
        let mut choices = vec![of("", NO_PROJECT.to_string())];
        choices.extend(self.projects.iter().map(|p| named(p)));
        if let Some(p) = on
            .as_deref()
            .filter(|p| !self.projects.iter().any(|x| x == p))
        {
            choices.push(named(p));
        }
        let mut row = dropdown("su-proj", "Project", choices);
        row.wide = true;
        if self.projects_listed && self.projects.is_empty() {
            row = row.tip("No chat has named a project folder that is still there.");
        }
        row
    }

    fn saver_row(&self) -> Row {
        let choices = saver::CHOICES
            .iter()
            .map(|(key, label, tip)| Choice {
                id: format!("su-saver:{key}"),
                text: label.to_string(),
                tip: tip.to_string(),
                on: *key == self.saver,
                ..Choice::default()
            })
            .collect();
        Row {
            write: true,
            ..dropdown("su-saver", "Token saver", choices).tip(SAVER_LINE)
        }
    }
}

fn dropdown(id: &str, label: &str, choices: Vec<Choice>) -> Row {
    Row {
        id: id.to_string(),
        choices,
        ..Row::new(Kind::Choice, label)
    }
}

/// The plan of a switch, as the page was shown it, and the button that runs it.
fn switch_rows(w: &Switching) -> Vec<Row> {
    let state = if w.pick.on { "on" } else { "off" };
    let mut r = vec![
        Row::gap(),
        Row::head(&format!("Switch {} {state}", w.label)),
    ];
    let Some(plan) = &w.plan else {
        r.push(Row::dim("Looking at what the switch would do..."));
        return r;
    };
    for i in list(plan, "rows") {
        let (what, target) = (s(i, "what"), s(i, "target"));
        r.push(match s(i, "action") {
            "run" => Row::text(&format!("runs: {what}")),
            "write" => Row::text(&format!("writes {target}: {what}")),
            "edit" => Row::text(&format!("edits {target}: {what}")),
            "copy" => Row::text(&format!("copies {target} into {}", s(i, "to"))),
            _ => Row::text(&format!("nothing to do: {what}")).tone(Tone::Dim),
        });
    }
    r.push(Row::dim(s(plan, "say")));
    let writes = n(plan, "writes");
    r.push(
        Row::writer(
            "su-sw-run",
            &format!("Switch {state}"),
            writes > 0 && !w.running,
        )
        .with_act("su-sw-cancel", "close", "Cancel", !w.running),
    );
    r
}

/// The mode a choices file's word means: anything but warn and deny is off.
fn mode_of(word: &str) -> &'static str {
    match word {
        "warn" => "warn",
        "deny" => "deny",
        _ => "off",
    }
}

/// The text of a plugin's details, line by line, and the way back.
fn details_rows(d: &Details) -> Vec<Row> {
    let mut r = vec![Row::head(&format!("Details: {}", d.name))];
    for line in d.text.lines() {
        if line.trim().is_empty() {
            r.push(Row::gap());
        } else {
            r.push(Row::text(line));
        }
    }
    r.push(Row::gap());
    r.push(Row::button("su-back", "Back", true));
    r
}

/// The tone of a row's state: what is in effect reads as text, what a rule
/// beats or a policy silences as a warning or dim.
fn tone_of(state: &str) -> Tone {
    match state {
        "in effect" => Tone::Normal,
        "deny wins" => Tone::Warn,
        _ => Tone::Dim,
    }
}

/// A section's rows: what the view said of the whole (header), the files it
/// could not read (notes), then each row with where it comes from.
fn view_rows(v: &Value) -> Vec<Row> {
    let mut r = Vec::new();
    for h in list(v, "header") {
        r.push(Row::dim(h.as_str().unwrap_or("")));
    }
    for n in list(v, "notes") {
        r.push(Row::text(n.as_str().unwrap_or("")).tone(Tone::Warn));
    }
    let rows = list(v, "rows");
    if rows.is_empty() {
        r.push(Row::dim("Nothing here."));
        return r;
    }
    let section = s(v, "section");
    for (at, i) in rows.iter().enumerate() {
        let (name, detail) = (s(i, "name"), s(i, "detail"));
        let text = if detail.is_empty() {
            name.to_string()
        } else {
            format!("{name}  -  {detail}")
        };
        let state = s(i, "state");
        // a row in effect says nothing of it: that is what a row is unless it
        // says otherwise
        let mut words = vec![s(i, "scope")];
        if state != "in effect" {
            words.push(state);
        }
        words.retain(|w| !w.is_empty());
        // a row that can be switched is a tick: on when it is, its place in the
        // view what the tick names
        let mut row = match i.get("switch") {
            Some(sw) => Row {
                write: true,
                ..Row::tick(
                    &format!("su-sw:{at}"),
                    &text,
                    sw["on"].as_bool() == Some(true),
                )
            },
            None => Row::text(&text).tone(tone_of(state)),
        };
        let (from, note) = (s(i, "from"), s(i, "note"));
        // a plugin that is in effect has its details; a marketplace has none
        if section == "plugins" && state == "in effect" && !detail.starts_with("marketplace;") {
            let id = format!("su-details:{name}");
            row = row.with_act(&id, "info", "Details", true);
        }
        if section == "files" && !from.is_empty() {
            let id = format!("su-open:{from}");
            row = row.with_act(&id, "open", "Open in VS Code", true);
        }
        r.push(row.detail(&words.join(", ")));
        match (from.is_empty(), note.is_empty()) {
            (true, true) => {}
            (false, true) => r.push(Row::dim(from)),
            (true, false) => r.push(Row::dim(note)),
            (false, false) => r.push(Row::dim(&format!("{from}  -  {note}"))),
        }
    }
    r.push(Row::dim(&plural(rows.len(), "row", "rows")));
    r
}
