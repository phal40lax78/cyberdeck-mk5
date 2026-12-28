// The History page (docs/maintenance-spec.md 3.4.2 and 6.4), pure like the
// pages beside it: the folder the mirror goes to with its synced-folder
// warning, the two ticks, the last pass, Back up now, the browse list and the
// plan-first Restore. A child of pages.rs, so it reads the page's rows and
// words; `State` hands it the presses, ticks and lines of its tags.
//
// The list is asked for when the page is first shown, not when the window
// opens: the folder may be on a drive that is not plugged in.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    Dialog, Effect, Event, Job, Row, Tag, Tone, list, n, plural, s, size_words, when_words,
};
use crate::maint::backup::{self, restore};
use chatq_core::setupchoices::Choices;

/// The rows that say what a pass came to.
const DONE: &str = "hist-done";
const ERROR: &str = "hist-error";

/// The words beside the folder (spec 6.4).
pub const FOLDER_LINE: &str = "A folder on another drive protects against a dead disk; this default protects only against a wrong delete. Chat Manager never uploads it; transcripts hold whatever passed through a chat's tools, secrets included.";
/// Added in the warning colour when the folder is synced (spec 6.4).
pub const SYNCED_LINE: &str =
    "This folder is synced: its sync service uploads every transcript, secrets included.";
/// What the page says of the chats `chatrm` archived (spec 6.5): the list
/// above has none of them, and the restore does not put them back.
pub const ARCHIVED_LINE: &str = "Chats you deleted with chatrm are in the backup's chatq\\archive folder, not in this list. To bring one back, copy its folder into data\\archive (Open folder opens both), then run chatrestore.";
/// How many chats the list shows; Restore all takes every one.
pub const CAP: usize = 200;

/// A restore plan as the page was shown it, and the options it was made from.
#[derive(Debug)]
pub struct RestorePlan {
    pub opts: restore::Options,
    pub plan: Value,
}

#[derive(Debug, Default)]
pub struct History {
    /// the folder in use, the default one spelled out
    pub dir: String,
    /// the folder is one the user picked
    pub custom: bool,
    pub daily: bool,
    pub file_history: bool,
    /// the sync services' folders (`OneDrive*` of the environment); a test
    /// sets its own
    pub sync_roots: Vec<String>,
    /// `data/backups/history`, as the default is spelled
    default_dir: String,
    /// `data/archive`, where chatrm puts the chats it deletes
    archive_dir: String,
    /// the list was asked for
    asked: bool,
    pub listed: bool,
    /// the mirror's chats, newest first, each with its `state`
    pub chats: Vec<Value>,
    pub list_error: Option<String>,
    /// `backup-last.json`
    pub last: Option<Value>,
    /// how the last Back up now ended, when that is worth a line
    pub note: Option<(Tone, String)>,
    pub plan: Option<RestorePlan>,
    pub planning: bool,
    /// the options of the plan being made
    asking: Option<restore::Options>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

/// The sync services' folders: what the `OneDrive*` variables name.
pub fn sync_roots_of_process() -> Vec<String> {
    std::env::vars_os()
        .filter(|(k, _)| {
            k.to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("onedrive")
        })
        .map(|(_, v)| v.to_string_lossy().into_owned())
        .filter(|v| !v.trim().is_empty())
        .collect()
}

/// A path split into lower-case segments, `/` and `\` alike.
fn segments(p: &str) -> Vec<String> {
    p.replace('/', "\\")
        .split('\\')
        .filter(|c| !c.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether `path` lies under a sync service's folder (spec 6.4): under one of
/// `roots`, or with a `Dropbox`, `Google Drive` or `My Drive` segment.
pub fn synced(path: &str, roots: &[String]) -> bool {
    let me = segments(path);
    if me
        .iter()
        .any(|c| matches!(c.as_str(), "dropbox" | "google drive" | "my drive"))
    {
        return true;
    }
    roots.iter().any(|r| {
        let r = segments(r);
        !r.is_empty() && me.len() >= r.len() && me[..r.len()] == r[..]
    })
}

impl History {
    /// From the choices and the last pass's file; `setup_dir` is `data/setup`.
    pub fn new(c: &Choices, setup_dir: &Path) -> History {
        let default_dir = setup_dir
            .parent()
            .unwrap_or(setup_dir)
            .join("backups")
            .join("history")
            .to_string_lossy()
            .into_owned();
        let picked = c.history.dir.trim();
        let last = std::fs::read(setup_dir.join("backup-last.json"))
            .ok()
            .and_then(|b| {
                serde_json::from_slice::<Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok()
            })
            .filter(Value::is_object);
        History {
            dir: if picked.is_empty() {
                default_dir.clone()
            } else {
                picked.to_string()
            },
            custom: !picked.is_empty(),
            daily: c.history.daily,
            file_history: c.history.file_history,
            sync_roots: sync_roots_of_process(),
            default_dir,
            archive_dir: setup_dir
                .parent()
                .unwrap_or(setup_dir)
                .join("archive")
                .to_string_lossy()
                .into_owned(),
            last,
            ..History::default()
        }
    }

    /// The first showing of the page asks for the list, later ones do not.
    pub fn want_list(&mut self) -> Vec<Effect> {
        if self.asked {
            return Vec::new();
        }
        self.asked = true;
        vec![Effect::Job(Job::HistoryList)]
    }

    fn list_again(&mut self) -> Effect {
        self.asked = true;
        Effect::Job(Job::HistoryList)
    }

    /// Whether the folder in use is a synced one.
    pub fn is_synced(&self) -> bool {
        synced(&self.dir, &self.sync_roots)
    }

    fn take_dir(&mut self, dir: &str) {
        if dir.is_empty() {
            return;
        }
        self.custom = segments(dir) != segments(&self.default_dir);
        self.dir = dir.to_string();
    }

    // ---- what the user does ----------------------------------------------

    /// A press of this page's buttons; None for an id that is not its own.
    /// `status` is the window's status line.
    pub fn press(&mut self, id: &str, writing: bool, status: &mut String) -> Option<Vec<Effect>> {
        let job = |j: Job| vec![Effect::Job(j)];
        Some(match id {
            "hist-pick" if !writing => vec![Effect::Dialog(Dialog::BackupFolder)],
            "hist-default" if !writing && self.custom => job(Job::HistorySet(backup::Change {
                dir: Some(String::new()),
                ..backup::Change::default()
            })),
            "hist-backup" if !writing => {
                self.note = None;
                *status = "Backing up your chats...".into();
                job(Job::BackupRun)
            }
            "hist-open" => {
                // the mirror, and data/archive when it is there (spec 6.5)
                let mut fx = vec![Effect::Open(PathBuf::from(&self.dir))];
                if Path::new(&self.archive_dir).is_dir() {
                    fx.push(Effect::Open(PathBuf::from(&self.archive_dir)));
                }
                fx
            }
            "restore-all" if !writing => self.plan_restore(
                restore::Options {
                    all: true,
                    ..restore::Options::default()
                },
                status,
            ),
            "restore-run" if !writing => {
                let Some(p) = &self.plan else {
                    return Some(Vec::new());
                };
                if n(&p.plan, "restorable") == 0 {
                    return Some(Vec::new());
                }
                *status = "Restoring...".into();
                job(Job::RestoreRun {
                    opts: p.opts.clone(),
                    plan_id: s(&p.plan, "planId").to_string(),
                })
            }
            "restore-cancel" => {
                self.plan = None;
                self.result = None;
                self.error = None;
                Vec::new()
            }
            _ => match id.strip_prefix("restore:") {
                Some(chat) if !writing => self.plan_restore(
                    restore::Options {
                        ids: vec![chat.to_string()],
                        ..restore::Options::default()
                    },
                    status,
                ),
                Some(_) => Vec::new(),
                None if id.starts_with("hist-") => Vec::new(),
                None => return None,
            },
        })
    }

    fn plan_restore(&mut self, opts: restore::Options, status: &mut String) -> Vec<Effect> {
        self.plan = None;
        self.result = None;
        self.error = None;
        self.planning = true;
        self.asking = Some(opts.clone());
        *status = "Looking at what the restore would do...".into();
        vec![Effect::Job(Job::RestorePlan(opts))]
    }

    /// The folder dialog answered.
    pub fn picked(&mut self, dir: &Path) -> Vec<Effect> {
        vec![Effect::Job(Job::HistorySet(backup::Change {
            dir: Some(dir.to_string_lossy().into_owned()),
            ..backup::Change::default()
        }))]
    }

    /// One of the two ticks; None for an id that is not its own.
    pub fn tick(&mut self, id: &str, on: bool) -> Option<Vec<Effect>> {
        let change = match id {
            "hist-daily" => {
                self.daily = on;
                backup::Change {
                    daily: Some(on),
                    ..backup::Change::default()
                }
            }
            "hist-fh" => {
                self.file_history = on;
                backup::Change {
                    file_history: Some(on),
                    ..backup::Change::default()
                }
            }
            _ => return None,
        };
        Some(vec![Effect::Job(Job::HistorySet(change))])
    }

    // ---- what the worker says --------------------------------------------

    pub fn on_event(&mut self, ev: &Event) -> Vec<Effect> {
        let line = &ev.line;
        let outcome = s(line, "outcome");
        let error = s(line, "error").to_string();
        let mut fx = Vec::new();
        match ev.tag {
            Tag::HistoryList => {
                self.listed = true;
                if outcome == "listed" {
                    self.take_dir(s(line, "dir"));
                    self.daily = line["daily"].as_bool().unwrap_or(self.daily);
                    self.file_history = line["fileHistory"].as_bool().unwrap_or(self.file_history);
                    let mut chats = list(line, "chats").to_vec();
                    // newest first: the time is `yyyy-mm-ddTHH:MM:SSZ`
                    chats.sort_by(|a, b| s(b, "modified").cmp(s(a, "modified")));
                    self.chats = chats;
                    self.last = line.get("last").filter(|v| v.is_object()).cloned();
                    self.list_error = None;
                } else {
                    self.chats.clear();
                    self.list_error = Some(error);
                }
            }
            Tag::HistorySet => {
                if outcome == "changed" {
                    let before = self.dir.clone();
                    self.take_dir(s(line, "dir"));
                    self.daily = line["daily"].as_bool().unwrap_or(self.daily);
                    self.file_history = line["fileHistory"].as_bool().unwrap_or(self.file_history);
                    self.error = None;
                    if self.dir != before {
                        // another folder: its chats, and a plan made of the old one, are not these
                        self.chats.clear();
                        self.listed = false;
                        self.list_error = None;
                        self.plan = None;
                        self.result = None;
                        self.note = None;
                        fx.push(self.list_again());
                    }
                } else {
                    // a tick was shown at once: read what was kept, so the
                    // page does not say a choice that was not written
                    self.error = Some(error);
                    fx.push(self.list_again());
                }
            }
            Tag::BackupRun => {
                self.note = match outcome {
                    "backedUp" if n(line, "copied") == 0 => Some((
                        Tone::Dim,
                        "Nothing had changed since the last pass.".to_string(),
                    )),
                    "backedUp" => None,
                    "partly" => Some((
                        Tone::Warn,
                        format!(
                            "Backed up, partly: {} could not be copied.",
                            plural(list(line, "failed").len(), "file", "files")
                        ),
                    )),
                    _ => Some((Tone::Error, error)),
                };
                fx.push(self.list_again());
            }
            Tag::RestorePlan => {
                self.planning = false;
                let opts = self.asking.take().unwrap_or_default();
                if outcome == "plan" {
                    self.plan = Some(RestorePlan {
                        opts,
                        plan: line.clone(),
                    });
                    self.error = None;
                } else {
                    self.plan = None;
                    self.error = Some(error);
                }
            }
            Tag::RestoreRun => {
                let opts = self.plan.take().map(|p| p.opts);
                match outcome {
                    "restored" | "partly" => {
                        self.result = Some(line.clone());
                        self.error = None;
                        fx.push(self.list_again());
                    }
                    "changed" => {
                        // what was shown is not what would be done: look again
                        self.error = Some(error);
                        if let Some(opts) = opts {
                            self.planning = true;
                            self.asking = Some(opts.clone());
                            fx.push(Effect::Job(Job::RestorePlan(opts)));
                        }
                    }
                    _ => {
                        self.error = Some(error);
                        self.result = Some(line.clone());
                    }
                }
            }
            _ => {}
        }
        fx
    }

    /// The row that says what the last pass came to.
    pub fn look(&self) -> Option<&'static str> {
        if self.error.is_some() {
            Some(ERROR)
        } else {
            self.note.as_ref().map(|_| DONE)
        }
    }

    // ---- the page's rows ---------------------------------------------------

    pub fn rows(&self, writing: bool) -> Vec<Row> {
        let mut folder = Row::text(&self.dir)
            .icon("folder")
            .icon_tip("Folder")
            .tip(FOLDER_LINE)
            .with_act("hist-pick", "edit", "Pick folder...", !writing);
        if self.custom {
            folder = folder.with_act("hist-default", "undo", "Use the default folder", !writing);
        }
        let mut r = vec![folder.with_act("hist-open", "folder", "Open folder", true)];
        if self.is_synced() {
            r.push(Row::text(SYNCED_LINE).tone(Tone::Warn));
        }
        r.push(Row::gap());
        r.push(Row::tick("hist-daily", "Daily pass", self.daily));
        r.push(Row::tick(
            "hist-fh",
            "Include rewind snapshots (file-history)",
            self.file_history,
        ));
        r.extend(self.last_rows());
        r.push(Row::writer("hist-backup", "Back up now", !writing).main());
        if let Some((tone, text)) = &self.note {
            r.push(Row::text(text).tone(*tone).id(DONE));
        }
        if let Some(e) = &self.error {
            r.push(Row::text(e).tone(Tone::Error).id(ERROR));
        }

        r.push(Row::gap());
        // the how-to is behind the heading's mark, its first sentence shown
        r.push(
            Row::head("Archived chats")
                .icon("info")
                .icon_tip(ARCHIVED_LINE),
        );
        let first = ARCHIVED_LINE.split_inclusive(". ").next();
        r.push(Row::dim(first.unwrap_or(ARCHIVED_LINE).trim_end()));
        r.push(Row::gap());
        r.push(Row::head("Chats in the backup"));
        match (&self.list_error, self.listed) {
            (Some(e), _) => r.push(Row::text(e).tone(Tone::Error)),
            (None, false) => r.push(Row::dim("Looking...")),
            (None, true) if self.chats.is_empty() => {
                r.push(Row::dim("None yet: Back up now makes the first pass."))
            }
            _ => {}
        }
        for c in self.chats.iter().take(CAP) {
            let mut row = chat_row(c);
            if matches!(s(c, "state"), restore::ONLY_BACKUP | restore::SHORTER) {
                let id = format!("restore:{}", s(c, "id"));
                row = row.with_act(&id, "undo", "Restore...", !writing && !self.planning);
            }
            r.push(row);
        }
        if self.chats.len() > CAP {
            r.push(Row::dim(&format!(
                "and {} more; Restore all takes every chat.",
                self.chats.len() - CAP
            )));
        }
        if !self.chats.is_empty() {
            r.push(Row::button(
                "restore-all",
                "Restore all...",
                !writing && !self.planning,
            ));
        }
        if self.planning && self.plan.is_none() {
            r.push(Row::dim("Looking..."));
        }
        if let Some(p) = &self.plan {
            r.extend(plan_rows(p, writing));
        }
        if let Some(done) = &self.result {
            r.extend(result_rows(done));
        }
        r
    }

    /// The last pass, from `backup-last.json`.
    fn last_rows(&self) -> Vec<Row> {
        let Some(l) = &self.last else {
            return vec![Row::dim("No pass yet.")];
        };
        let when = when_words(s(l, "at"));
        let mut r = Vec::new();
        match s(l, "outcome") {
            "partly" => {
                r.push(Row::text(&format!("Last pass: {when}, partly backed up.")).tone(Tone::Warn))
            }
            _ => r.push(
                Row::text(&format!(
                    "Last pass: {when}, {} copied ({}).",
                    plural(n(l, "copied") as usize, "file", "files"),
                    size_words(n(l, "bytes"))
                ))
                .tone(Tone::Ok),
            ),
        }
        let to = s(l, "dir");
        if !to.is_empty() && segments(to) != segments(&self.dir) {
            r.push(Row::dim(&format!(
                "That pass went to {to}; the next one fills this folder whole."
            )));
        }
        r
    }
}

/// The mark of a chat's state; None for a state this page does not know.
fn state_mark(state: &str) -> Option<(&'static str, Tone)> {
    Some(match state {
        restore::IN_CLAUDE | restore::IN_CODEX => ("done", Tone::Dim),
        restore::ONLY_BACKUP => ("box", Tone::Warn),
        restore::SHORTER => ("cut", Tone::Warn),
        restore::NOT_RESTORABLE => ("failed", Tone::Faint),
        _ => return None,
    })
}

/// One chat of the list: its title, and project, date, size and the mark of
/// its state.
fn chat_row(c: &Value) -> Row {
    let title = match s(c, "title") {
        "" => s(c, "id"),
        t => t,
    };
    let project = match c.get("cwd").and_then(Value::as_str) {
        Some(cwd) => cwd
            .trim_end_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(cwd),
        None => s(c, "key"),
    };
    let date = s(c, "modified").get(..10).unwrap_or("");
    let row = Row::text(title);
    let about = format!("{project}  {date}  {}", size_words(n(c, "bytes")));
    let state = s(c, "state");
    match state_mark(state) {
        Some((mark, tone)) => row.detail(&about).sign(mark, tone, state).column(),
        None => row.detail(&format!("{about}  {state}")),
    }
}

/// The plan of a restore, as the undo's is shown: what each chat would do,
/// and the button that runs this plan.
fn plan_rows(p: &RestorePlan, writing: bool) -> Vec<Row> {
    let chats = list(&p.plan, "chats");
    let todo = n(&p.plan, "restorable") as usize;
    let mut r = vec![
        Row::gap(),
        Row::head(if p.opts.all {
            "Restore all chats"
        } else {
            "Restore"
        }),
    ];
    for c in chats {
        let title = match s(c, "title") {
            "" => s(c, "id"),
            t => t,
        };
        let refused = s(c, "action") == "refused";
        let what = match s(c, "action") {
            "replace" => "replace Claude's shorter copy (it is moved aside first)",
            "restore" => "put back",
            _ => "not restored",
        };
        let more = [s(c, "why"), s(c, "note")]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("; ");
        let row = Row::text(&format!("{title}  {what}"));
        r.push(if refused {
            row.tone(Tone::Warn).detail(&more)
        } else {
            row.detail(&more)
        });
    }
    r.push(
        Row::text(&format!(
            "{} of {} can be restored.",
            todo,
            plural(chats.len(), "chat", "chats")
        ))
        .tone(if todo > 0 { Tone::Ok } else { Tone::Warn }),
    );
    r.push(
        Row::writer("restore-run", "Restore", todo > 0 && !writing).with_act(
            "restore-cancel",
            "close",
            "Cancel",
            true,
        ),
    );
    r
}

fn result_rows(done: &Value) -> Vec<Row> {
    let outcome = s(done, "outcome");
    let mut r = vec![
        Row::gap(),
        Row::head(match outcome {
            "restored" => "Restored",
            "partly" => "Restored, partly",
            _ => "Not restored",
        }),
    ];
    match outcome {
        "restored" => r.push(Row::text(s(done, "say")).tone(Tone::Ok)),
        "partly" => r.push(Row::text(s(done, "say")).tone(Tone::Warn)),
        _ => r.push(Row::text(s(done, "error")).tone(Tone::Error)),
    }
    for c in list(done, "notRestored") {
        r.push(Row::text(&format!("{}: {}", s(c, "id"), s(c, "why"))).tone(Tone::Warn));
    }
    let aside = list(done, "movedAside").len();
    if aside > 0 {
        r.push(Row::dim(&format!(
            "{} moved aside to {}.",
            plural(aside, "file", "files"),
            s(done, "asideFolder")
        )));
    }
    for f in list(done, "failed") {
        r.push(Row::text(&format!("{}: {}", s(f, "id"), s(f, "why"))).tone(Tone::Error));
    }
    for t in list(done, "todo") {
        if let Some(t) = t.as_str() {
            r.push(Row::dim(t));
        }
    }
    r
}
