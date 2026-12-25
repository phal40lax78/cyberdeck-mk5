// CHATQ_SETTINGS_DRIVE (docs/settings-window-spec.md 3.8): the lines of a test
// file, read by the window itself every 100 ms and acted on through Slint's
// own `dispatch_event`, setters and callbacks, never through the real
// keyboard or mouse. The grammar and the phone's readback are
// phone/drive.rs; this file runs each [Drive] on the shell and writes the
// `text <id>` readbacks. The console's drive file is the pattern
// (console/drive.rs).
//
// The notes for a line that could not be acted on go to
// `data/drive-text/phone-drive.log`, the file the phone's drive has always
// written them to.

use std::path::PathBuf;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use super::{Shell, with_shell};
use crate::kit;
use crate::maint::pages::{Kind, Row};
use crate::open;
use crate::phone::drive::{self, Drive, Until};
use crate::settings::pages::PageId;
use crate::settings::view::PhoneUi;

/// The drive file, and the lines read from it (kit/drive.rs `Script`).
pub(super) struct Driver {
    file: Option<PathBuf>,
    timer: Timer,
    script: kit::drive::Script<Drive, Until>,
}

impl Driver {
    /// The seam is for a test run alone (CHATQ_NOFRONT is set by every one).
    pub(super) fn new() -> Driver {
        Driver {
            file: std::env::var_os("CHATQ_SETTINGS_DRIVE")
                .filter(|v| !v.is_empty() && open::nofront())
                .map(PathBuf::from),
            timer: Timer::default(),
            script: kit::drive::Script::new(),
        }
    }

    /// An answer came: one more for a `wait` of its kind to take.
    pub(super) fn arrive(&self, u: Until) {
        self.script.arrive(u);
    }
}

impl Shell {
    /// The timer that reads the file, if there is one.
    pub(super) fn start_drive(&self) {
        if self.drive.file.is_some() {
            self.drive
                .timer
                .start(TimerMode::Repeated, Duration::from_millis(100), || {
                    with_shell(|s| s.poll_drive());
                });
        }
    }

    /// What the drive has to say of a line it could not act on. Not the
    /// phone-setup.log (3.4 of the phone's spec lists what that holds, and
    /// nothing else): a file of its own among the drive's.
    fn drive_note(&self, text: &str) {
        kit::drive::note(&self.data, "phone-drive.log", text);
    }

    /// The file's lines read (the file taken away), then every line that is
    /// not held behind a `wait` run.
    fn poll_drive(&self) {
        let d = &self.drive;
        let lines = d.file.as_deref().and_then(kit::drive::take);
        for line in lines.iter().flatten() {
            match drive::parse(line) {
                Ok(l) => d.script.push(l),
                Err(e) => self.drive_note(&e),
            }
        }
        while let Some(line) = d.script.next(|t| self.drive_note(t)) {
            self.drive(line);
        }
    }

    fn drive(&self, d: Drive) {
        let p = self.ui.global::<PhoneUi>();
        match d {
            Drive::Set { id, text } => {
                if drive::box_disabled(&p, &id) {
                    self.drive_note(&format!("set {id}: disabled"));
                } else if drive::set_box(&p, &id, &text) {
                    // a set does not call `edited`, as a key typed does
                    self.phone.edited(self, &id, &text);
                } else {
                    self.drive_note(&format!("set {id}: no such box"));
                }
            }
            Drive::Click(id) => match (drive::press_id(&id), drive::button_enabled(&p, &id)) {
                (Some(press), Some(true)) => p.invoke_press(press.into()),
                (Some(_), Some(false)) => self.drive_note(&format!("click {id}: disabled")),
                _ => self.drive_note(&format!("click {id}: no such button")),
            },
            Drive::Key(k) => kit::drive::press(self.ui.window(), k.keys()),
            Drive::Type(text) => kit::drive::type_text(self.ui.window(), &text),
            // a control on a hidden tab is out of reach, as it reads
            // `hidden`: its keys would otherwise go unseen
            Drive::Focus(id) if !drive::on_view(&p, &id) => {
                self.drive_note(&format!("focus {id}: hidden"));
            }
            Drive::Focus(id) => self.ui.invoke_focus_id(id.into()),
            Drive::Tick { id, on } => self.drive_tick(&id, on),
            Drive::Wait(u) => self.drive.script.wait(u),
            // the model sees the time go: the notes and the countdown
            Drive::Clock(s) => self.phone.skew_by(self, s),
            Drive::Text(id) => self.write_text(&id),
            // the title bar's X: the window's one close rule
            Drive::Close => self.close(),
            Drive::Page(id) => {
                if PageId::parse(&id).is_some() || id.starts_with("setup:") {
                    self.pick_elsewhere(&id);
                } else {
                    self.drive_note(&format!("page {id}: no such page"));
                }
            }
            Drive::Row { id, set } => self.drive_row(&id, set.as_deref()),
        }
    }

    /// A tick box clicked to the state asked for; one already so, or one the
    /// view disables, is left as it is.
    fn drive_tick(&self, id: &str, on: bool) {
        let p = self.ui.global::<PhoneUi>();
        if let Some(flag) = drive::flag_id(id) {
            match drive::tick_state(&p, id) {
                Some((_, false)) => self.drive_note(&format!("tick {id}: disabled")),
                Some((now, true)) if now != on => p.invoke_flag(flag.into(), on),
                _ => {}
            }
        } else if let Some((list, i)) = drive::list_of(id) {
            match drive::row_state(&p, list, i) {
                Some((_, false)) => self.drive_note(&format!("tick {id}: disabled")),
                Some((now, true)) if now != on => p.invoke_list_tick(list.into(), i as i32, on),
                Some(_) => {}
                None => self.drive_note(&format!("tick {id}: no such row")),
            }
        } else {
            self.drive_note(&format!("tick {id}: no such box"));
        }
    }

    /// A `row` line: a row of General, Skin or the Maintenance page shown, or
    /// a choice or an icon of one ([row_step]).
    fn drive_row(&self, id: &str, set: Option<&str>) {
        match row_step(&self.rows_on_view(), id, set) {
            Step::Press(id) => self.ui.invoke_press(id.into()),
            Step::Tick(id, on) => self.ui.invoke_tick(id.into(), on),
            Step::Edit(id, text) => self.ui.invoke_edited(id.into(), text.into()),
            Step::Stay => {}
            Step::Note(why) => self.drive_note(&format!("row {id}: {why}")),
        }
    }

    /// `text <id>`: the element's text in `<data>/drive-text/`, as
    /// `phone-<id>.txt` for the phone's ids and `settings-<id>.txt` for the
    /// window's own.
    fn write_text(&self, id: &str) {
        if !kit::drive::name_ok(id, &[':']) {
            self.drive_note(&format!("text {id}: no such element"));
            return;
        }
        let p = self.ui.global::<PhoneUi>();
        let phone = drive::tab_text(&p, &self.phone.state(), id).or_else(|| drive::text_of(&p, id));
        let (prefix, text) = match phone {
            Some(t) => ("phone", Some(t)),
            None => ("settings", self.window_text(id)),
        };
        let Some(text) = text else {
            self.drive_note(&format!("text {id}: no such element"));
            return;
        };
        let name = format!("{prefix}-{}", id.replace(':', "-"));
        if let Err(e) = kit::drive::write_text(&self.data, &name, &text) {
            self.drive_note(&format!("text {id}: not written: {e}"));
        }
    }

    /// What of the window itself reads: its title, the page shown, the
    /// sidebar and the tabs (a line an entry: id, label, `on` or `off`, `dot`
    /// or `-`), the status line of General, Skin and Desk device, and a row (its kind, `on` or
    /// `off`, `enabled` or `disabled`, its text, its value - a choice or slider
    /// row's value the words it shows), `hidden` for a Maintenance row while
    /// another page is shown.
    pub(super) fn window_text(&self, id: &str) -> Option<String> {
        match id {
            "title" => return Some(crate::settings::title().to_string()),
            "page" => return Some(self.shown_page().word().to_string()),
            "sidebar" | "tabs" => {
                let items = match id {
                    "tabs" => self.tabs(),
                    _ => self.items(),
                };
                return Some(
                    items
                        .iter()
                        .map(|i| {
                            format!(
                                "{}\t{}\t{}\t{}",
                                i.id,
                                i.label,
                                if i.on { "on" } else { "off" },
                                if i.dot { "dot" } else { "-" }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            "status" if self.in_prefs.get().is_some() => {
                return Some(self.prefs_status());
            }
            _ => {}
        }
        let mut row = self.rows_on_view().into_iter().find(|r| r.id == id);
        if row.is_none() && self.maint_started.get() {
            self.state
                .borrow()
                .rows()
                .into_iter()
                .find(|r| r.id == id)?;
            return Some("hidden".into());
        }
        if let Some(r) = &mut row
            && matches!(r.kind, Kind::Choice | Kind::Slider)
        {
            r.value = r.shown().to_string();
        }
        let mut row = row?;
        if row.secret && !row.value.is_empty() {
            row.value = "(set)".into();
        }
        Some(format!(
            "{:?}\n{}\n{}\n{}\n{}",
            row.kind,
            if row.on { "on" } else { "off" },
            if row.enabled { "enabled" } else { "disabled" },
            row.text,
            row.value
        ))
    }
}

/// What a `row` line does to the rows on view.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Press(String),
    Tick(String, bool),
    Edit(String, String),
    /// it is so already
    Stay,
    /// why it could not be done
    Note(String),
}

/// A `row` line against `rows`, by the row's id: a button pressed, a tick set
/// `on` or `off` (a radio only turns on), a field given the text. A choice or a
/// slider's stop is named by its own id (`theme:light`) or its row's and its
/// name (`theme light`): picked, or in a checklist ticked `on` or `off`, turned
/// over with neither said. An icon is pressed by its own id (`import`,
/// `export:default`), which may be its row's where the row has nothing to press.
fn row_step(rows: &[Row], id: &str, set: Option<&str>) -> Step {
    let note = |why: &str| Step::Note(why.to_string());
    let choice = |to: &str, set: Option<&str>| {
        let (row, c) = rows
            .iter()
            .find_map(|r| Some((r, r.choices.iter().find(|c| c.id == to)?)))?;
        Some(if !row.enabled || c.off {
            note("disabled")
        } else if !row.multi {
            Step::Press(c.id.clone())
        } else {
            let on = match set {
                Some("on") => true,
                Some("off") => false,
                _ => !c.on,
            };
            if on == c.on {
                Step::Stay
            } else {
                Step::Tick(c.id.clone(), on)
            }
        })
    };
    let act = rows.iter().flat_map(|r| &r.acts).find(|a| a.id == id);
    let row = rows.iter().find(|r| r.id == id).filter(|r| {
        let bare = matches!(
            r.kind,
            Kind::Choice | Kind::Slider | Kind::Text | Kind::Head | Kind::Part
        );
        !(bare && set.is_none() && act.is_some())
    });
    let Some(row) = row else {
        return match act {
            Some(a) if !a.enabled => note("disabled"),
            Some(_) => Step::Press(id.to_string()),
            None => choice(id, set).unwrap_or_else(|| note("no such row on view")),
        };
    };
    match (row.kind, set) {
        (Kind::Choice | Kind::Slider, Some(name)) => choice(&format!("{id}:{name}"), None)
            .unwrap_or_else(|| note(&format!("no choice {name}"))),
        (Kind::Button | Kind::Fold, _) if row.enabled => Step::Press(id.to_string()),
        (Kind::Tick | Kind::Radio | Kind::Cells, _) if row.enabled => {
            let on = match set {
                Some("on") => true,
                Some("off") => false,
                _ => !row.on,
            };
            if on == row.on {
                Step::Stay
            } else {
                Step::Tick(id.to_string(), on)
            }
        }
        (Kind::Field, Some(text)) if row.enabled => Step::Edit(id.to_string(), text.to_string()),
        (Kind::Button | Kind::Tick | Kind::Radio | Kind::Cells | Kind::Field, _)
            if !row.enabled =>
        {
            note("disabled")
        }
        _ => note("nothing to do with it"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::pages::{Act, Choice};

    /// A dropdown, a checklist and a slider are worked by their choices' ids,
    /// and an icon by its own, its row's id included.
    #[test]
    fn a_row_line_works_a_dropdown_a_checklist_a_slider_and_an_icon() {
        let c = |id: &str, on| Choice {
            id: id.into(),
            text: id.into(),
            on,
            ..Choice::default()
        };
        let act = |id: &str, enabled| Act {
            id: id.into(),
            icon: "refresh",
            tip: String::new(),
            enabled,
        };
        let row = |kind, id: &str, choices| Row {
            id: id.into(),
            choices,
            ..Row::new(kind, id)
        };
        let mut skin = row(Kind::Choice, "skin", vec![c("skin:a", true)]);
        skin.acts = vec![act("skin", true)];
        let mut list = row(Kind::Choice, "priv", vec![c("priv:a", true)]);
        list.multi = true;
        let slide = row(
            Kind::Slider,
            "size",
            vec![c("size:1", true), c("size:2", false)],
        );
        let mut greyed = row(Kind::Choice, "off", vec![c("off:a", false)]);
        greyed.enabled = false;
        greyed.acts = vec![act("undo", false)];
        let rows = [skin, list, slide, greyed];
        let step = |id: &str, set: Option<&str>| row_step(&rows, id, set);
        let press = |id: &str| Step::Press(id.to_string());

        assert_eq!(step("skin", None), press("skin"));
        assert_eq!(step("skin", Some("a")), press("skin:a"));
        assert_eq!(step("skin:a", None), press("skin:a"));
        assert_eq!(step("size", Some("2")), press("size:2"));
        assert_eq!(step("size:2", None), press("size:2"));
        let off = Step::Tick("priv:a".into(), false);
        assert_eq!(step("priv:a", None), off);
        assert_eq!(step("priv:a", Some("off")), off);
        assert_eq!(step("priv", Some("a")), off);
        assert_eq!(step("priv:a", Some("on")), Step::Stay);
        let disabled = Step::Note("disabled".into());
        assert_eq!(step("off:a", None), disabled);
        assert_eq!(step("off", Some("a")), disabled);
        assert_eq!(step("undo", None), disabled);
        assert_eq!(step("priv", Some("z")), Step::Note("no choice z".into()));
        assert_eq!(
            step("size", None),
            Step::Note("nothing to do with it".into())
        );
        assert_eq!(step("gone", None), Step::Note("no such row on view".into()));
    }
}
